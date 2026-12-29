//! The engine's objects, read from inside the game.
//!
//! Every object is in one global array and has a name, a class and an owner. Where
//! a script variable sits in its object is itself recorded in an object, so only
//! the layout of these basics is assumed here.

use splinter_api_sdk::signature;

/// Code that reads the global array of objects, and where in it the address is.
const OBJECTS: (&str, usize) = ("8b 0d ?? ?? ?? ?? 8b 0c b1 39 59 18 0f 85 ?? ?? ?? ?? 39 59 34 0f", 2);
/// The same for the global array of names.
const NAMES: (&str, usize) = ("85 c0 74 1d 8b 0d ?? ?? ?? ?? 8b 14 b9 83 c2 0c 52 e8", 6);

// Object
pub(crate) const INDEX: usize = 0x04;
const OUTER: usize = 0x18;
pub(crate) const NAME: usize = 0x20;
const CLASS: usize = 0x24;
/// A class's parent class.
const SUPER: usize = 0x28;
/// Where a property's value is in the objects that have it.
const PROPERTY_OFFSET: usize = 0x44;
/// Which bit of that word a true/false property is.
const BOOL_MASK: usize = 0x54;
/// The text in a name.
const NAME_TEXT: usize = 0x0C;

/// The engine's `TArray`.
#[repr(C)]
struct Array {
    data: *const *const u8,
    len: u32,
    max: u32,
}

#[derive(Clone, Copy)]
pub struct Game {
    objects: *const Array,
    names: *const Array,
}

// The pointers are only followed on the game's thread.
unsafe impl Send for Game {}

pub(crate) unsafe fn word(at: *const u8, offset: usize) -> u32 {
    at.add(offset).cast::<u32>().read_unaligned()
}

pub(crate) unsafe fn pointer(at: *const u8, offset: usize) -> *const u8 {
    at.add(offset).cast::<*const u8>().read_unaligned()
}

impl Array {
    unsafe fn items(&self) -> &[*const u8] {
        if self.data.is_null() {
            return &[];
        }
        std::slice::from_raw_parts(self.data, self.len as usize)
    }
}

impl Game {
    pub fn find() -> Result<Game, String> {
        let array = |(pattern, at): (&str, usize)| -> Result<*const Array, String> {
            let code = signature::locate(pattern)? as *const u8;
            Ok(unsafe { pointer(code, at) }.cast())
        };
        Ok(Game { objects: array(OBJECTS)?, names: array(NAMES)? })
    }

    pub(crate) unsafe fn objects(&self) -> &[*const u8] {
        (*self.objects).items()
    }

    /// The number the engine knows a name by.
    pub(crate) unsafe fn name_number(&self, text: &str) -> Option<u32> {
        let found = (*self.names).items().iter().position(|&name| {
            !name.is_null() && {
                let have = name.add(NAME_TEXT);
                // stops at the first difference, so it does not read past the end
                text.bytes().chain(Some(0)).enumerate().all(|(i, want)| *have.add(i) == want)
            }
        })?;
        Some(found as u32)
    }

    /// Whether `object` still is the object that was at this place in the array.
    pub(crate) unsafe fn alive(&self, index: u32, object: *const u8) -> bool {
        self.objects().get(index as usize) == Some(&object)
    }

    /// Where the property `name` of the class `owner`, of this kind, is in its
    /// objects. None until the game has loaded the class.
    pub(crate) unsafe fn offset(&self, owner: u32, name: u32, kind: u32) -> Option<usize> {
        Some(word(self.property(owner, name, &[kind])?, PROPERTY_OFFSET) as usize)
    }

    /// The property `name` of the class `owner`.
    unsafe fn property(&self, owner: u32, name: u32, kind: &[u32]) -> Option<*const u8> {
        self.objects().iter().copied().find(|&object| {
            if object.is_null() || word(object, NAME) != name {
                return false;
            }
            let (outer, class) = (pointer(object, OUTER), pointer(object, CLASS));
            !outer.is_null() && word(outer, NAME) == owner && !class.is_null() && kind.contains(&word(class, NAME))
        })
    }

    pub(crate) unsafe fn is_a(&self, object: *const u8, class_name: u32) -> bool {
        let mut class = pointer(object, CLASS);
        while !class.is_null() {
            if word(class, NAME) == class_name {
                return true;
            }
            class = pointer(class, SUPER);
        }
        false
    }
}

/// Where the variables this mod uses are.
#[derive(Clone, Copy)]
struct Layout {
    /// The name number of the class the players are controlled by.
    player_controller: u32,
    pawn: usize,
    invisible: usize,
    mask: u32,
}

impl Layout {
    /// None until the game has loaded its classes.
    unsafe fn read(game: &Game) -> Option<Layout> {
        let number = |text| game.name_number(text);
        let pawn = game.property(number("Controller")?, number("Pawn")?, &[number("ObjectProperty")?])?;
        let invisible = game.property(number("Pawn")?, number("bInvisible")?, &[number("BoolProperty")?])?;
        Some(Layout {
            player_controller: number("PlayerController")?,
            pawn: word(pawn, PROPERTY_OFFSET) as usize,
            invisible: word(invisible, PROPERTY_OFFSET) as usize,
            mask: word(invisible, BOOL_MASK),
        })
    }
}

/// How many frames pass between looks for the players.
const LOOK_EVERY: u32 = 30;

/// Keeps the players invisible while asked to.
pub struct Players {
    game: Game,
    layout: Option<Layout>,
    /// The player controllers last seen, with their places in the object array.
    controllers: Vec<(u32, usize)>,
    wait: u32,
    /// The pawns made invisible in the last frame.
    pawns: Vec<usize>,
    was_on: bool,
    count: usize,
}

impl Players {
    pub fn new(game: Game) -> Players {
        Players { game, layout: None, controllers: Vec::new(), wait: 0, pawns: Vec::new(), was_on: false, count: 0 }
    }

    /// Times the looks by a frame number both co-op copies count alike, so that
    /// they find new objects in the same frame. Call before `apply`.
    pub fn follow(&mut self, frame: u32) {
        self.wait = (LOOK_EVERY - frame % LOOK_EVERY) % LOOK_EVERY;
    }

    /// Call once per frame. Gives the number of players made invisible when it
    /// changes. Turning it off makes them visible once, and after that leaves the
    /// flag to the game, whose scripts may use it.
    ///
    /// # Safety
    /// Must run on the game's thread.
    pub unsafe fn apply(&mut self, on: bool) -> Option<usize> {
        if !on && !self.was_on {
            return None;
        }
        // look at once when it is switched, so that nothing is missed
        if self.wait == 0 || on != self.was_on {
            self.wait = LOOK_EVERY;
            self.look();
        }
        self.wait -= 1;
        self.was_on = on;
        self.pawns.clear();
        let layout = self.layout?;
        for &(index, controller) in &self.controllers {
            let controller = controller as *const u8;
            if !self.game.alive(index, controller) {
                continue;
            }
            let pawn = pointer(controller, layout.pawn);
            if pawn.is_null() {
                continue;
            }
            let flags = pawn.add(layout.invisible).cast::<u32>().cast_mut();
            let value = flags.read_unaligned();
            flags.write_unaligned(if on { value | layout.mask } else { value & !layout.mask });
            if on {
                self.pawns.push(pawn as usize);
            }
        }
        let count = self.pawns.len();
        (count != self.count).then(|| {
            self.count = count;
            count
        })
    }

    /// Whether this actor is a player's pawn that was made invisible.
    pub fn hides(&self, actor: usize) -> bool {
        self.pawns.contains(&actor)
    }

    unsafe fn look(&mut self) {
        if self.layout.is_none() {
            self.layout = Layout::read(&self.game);
        }
        let Some(layout) = self.layout else { return };
        self.controllers.clear();
        for &object in self.game.objects() {
            if !object.is_null() && self.game.is_a(object, layout.player_controller) {
                self.controllers.push((word(object, INDEX), object as usize));
            }
        }
    }
}

/// Keeps the players from being hurt while asked to, with the engine's own
/// `EPlayerController.bInvincible`: their damage and their deadly falls check it.
pub struct Shield {
    game: Game,
    /// The class's name number, and where the flag is. None until it is loaded.
    flag: Option<(u32, usize, u32)>,
    /// The player controllers last seen, with their places in the object array.
    controllers: Vec<(u32, usize)>,
    wait: u32,
    was_on: bool,
    count: usize,
}

impl Shield {
    pub fn new(game: Game) -> Shield {
        Shield { game, flag: None, controllers: Vec::new(), wait: 0, was_on: false, count: 0 }
    }

    /// As `Players::follow`.
    pub fn follow(&mut self, frame: u32) {
        self.wait = (LOOK_EVERY - frame % LOOK_EVERY) % LOOK_EVERY;
    }

    /// Call once per frame. Gives the number of players protected when it
    /// changes. Turning it off clears the flag once, and after that leaves it to
    /// the game, which sets it during blasts.
    ///
    /// # Safety
    /// Must run on the game's thread.
    pub unsafe fn apply(&mut self, on: bool) -> Option<usize> {
        if !on && !self.was_on {
            return None;
        }
        if self.wait == 0 || on != self.was_on {
            self.wait = LOOK_EVERY;
            self.look();
        }
        self.wait -= 1;
        self.was_on = on;
        let (_, offset, mask) = self.flag?;
        let mut count = 0;
        for &(index, controller) in &self.controllers {
            let controller = controller as *const u8;
            if !self.game.alive(index, controller) {
                continue;
            }
            let flags = controller.add(offset).cast::<u32>().cast_mut();
            let value = flags.read_unaligned();
            flags.write_unaligned(if on { value | mask } else { value & !mask });
            count += on as usize;
        }
        (count != self.count).then(|| {
            self.count = count;
            count
        })
    }

    unsafe fn look(&mut self) {
        if self.flag.is_none() {
            self.flag = self.find_flag();
        }
        let Some((class, ..)) = self.flag else { return };
        self.controllers.clear();
        for &object in self.game.objects() {
            if !object.is_null() && self.game.is_a(object, class) {
                self.controllers.push((word(object, INDEX), object as usize));
            }
        }
    }

    unsafe fn find_flag(&self) -> Option<(u32, usize, u32)> {
        let number = |text| self.game.name_number(text);
        let class = number("EPlayerController")?;
        let property = self.game.property(class, number("bInvincible")?, &[number("BoolProperty")?])?;
        Some((class, word(property, PROPERTY_OFFSET) as usize, word(property, BOOL_MASK)))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A stand-in for the game's memory. The tests are 32-bit like the game, so a
    /// pointer is one word.
    #[derive(Default)]
    pub(crate) struct World {
        names: Vec<*const u8>,
        objects: Vec<*const u8>,
    }

    pub(crate) fn address(of: &[u32]) -> u32 {
        of.as_ptr() as u32
    }

    impl World {
        pub(crate) fn name(&mut self, text: &str) -> u32 {
            let mut bytes = vec![0u8; NAME_TEXT];
            bytes.extend(text.bytes().chain(Some(0)));
            self.names.push(bytes.leak().as_ptr());
            self.names.len() as u32 - 1
        }

        pub(crate) fn object(&mut self, name: u32, class: u32, outer: u32) -> &'static mut [u32] {
            let object = vec![0u32; 256].leak();
            object[INDEX / 4] = self.objects.len() as u32;
            object[NAME / 4] = name;
            object[CLASS / 4] = class;
            object[OUTER / 4] = outer;
            self.objects.push(object.as_ptr().cast());
            object
        }

        /// A property of the class at `owner`, whose kind is the class at `kind`.
        pub(crate) fn property(&mut self, name: u32, kind: u32, owner: u32, offset: usize) {
            self.object(name, kind, owner)[PROPERTY_OFFSET / 4] = offset as u32;
        }

        pub(crate) fn game(self) -> Game {
            Game { objects: array(self.objects.leak()), names: array(self.names.leak()) }
        }
    }

    fn array(items: &[*const u8]) -> &'static Array {
        Box::leak(Box::new(Array { data: items.as_ptr(), len: items.len() as u32, max: items.len() as u32 }))
    }

    /// One player and one guard, whose pawns already have another flag set.
    fn world() -> (Players, &'static mut [u32], &'static mut [u32]) {
        let mut w = World::default();
        let [controller, pawn, object_property, bool_property, player_controller, ai, b_invisible] =
            ["Controller", "Pawn", "ObjectProperty", "BoolProperty", "PlayerController", "AIController", "bInvisible"]
                .map(|text| w.name(text));
        let object_property = address(w.object(object_property, 0, 0));
        let bool_property = address(w.object(bool_property, 0, 0));
        let controller_class = address(w.object(controller, 0, 0));
        let pawn_class = address(w.object(pawn, 0, 0));
        let player_class = w.object(player_controller, 0, 0);
        player_class[SUPER / 4] = controller_class;
        let player_class = address(player_class);
        let ai_class = w.object(ai, 0, 0);
        ai_class[SUPER / 4] = controller_class;
        let ai_class = address(ai_class);
        w.object(pawn, object_property, controller_class)[PROPERTY_OFFSET / 4] = 0x40;
        let property = w.object(b_invisible, bool_property, pawn_class);
        property[PROPERTY_OFFSET / 4] = 0x50;
        property[BOOL_MASK / 4] = 0x80;

        let mut pawns = Vec::new();
        for class in [player_class, ai_class] {
            let body = w.object(pawn, pawn_class, 0);
            body[0x50 / 4] = 1;
            w.object(controller, class, 0)[0x40 / 4] = address(body);
            pawns.push(body);
        }
        let game = w.game();
        let guard = pawns.pop().unwrap();
        (Players::new(game), pawns.pop().unwrap(), guard)
    }

    #[test]
    fn only_the_players_are_made_invisible_and_visible_again() {
        let (mut players, player, guard) = world();
        assert_eq!(unsafe { players.apply(true) }, Some(1));
        assert_eq!((player[0x50 / 4], guard[0x50 / 4]), (0x81, 1));
        assert!(players.hides(player.as_ptr() as usize));
        assert!(!players.hides(guard.as_ptr() as usize));
        assert_eq!(unsafe { players.apply(true) }, None, "no change to report");
        assert_eq!(unsafe { players.apply(false) }, Some(0));
        assert!(!players.hides(player.as_ptr() as usize));
        assert_eq!(player[0x50 / 4], 1);
    }

    #[test]
    fn only_the_players_are_protected_until_switched_off() {
        let mut w = World::default();
        let [bool_property, controller, engine_player, player, b_invincible] =
            ["BoolProperty", "Controller", "PlayerController", "EPlayerController", "bInvincible"].map(|text| w.name(text));
        let bool_property = address(w.object(bool_property, 0, 0));
        let controller_class = address(w.object(controller, 0, 0));
        let engine_class = w.object(engine_player, 0, 0);
        engine_class[SUPER / 4] = controller_class;
        let engine_class = address(engine_class);
        let player_class = w.object(player, 0, 0);
        player_class[SUPER / 4] = engine_class;
        let player_class = address(player_class);
        let property = w.object(b_invincible, bool_property, player_class);
        property[PROPERTY_OFFSET / 4] = 0x60;
        property[BOOL_MASK / 4] = 0x4;
        let ours = w.object(player, player_class, 0);
        // one of the engine's own class has no such flag
        let other = w.object(engine_player, engine_class, 0);
        ours[0x60 / 4] = 1;
        other[0x60 / 4] = 1;
        let mut shield = Shield::new(w.game());

        assert_eq!(unsafe { shield.apply(false) }, None);
        assert_eq!(unsafe { shield.apply(true) }, Some(1));
        assert_eq!((ours[0x60 / 4], other[0x60 / 4]), (5, 1));
        assert_eq!(unsafe { shield.apply(true) }, None, "no change to report");
        assert_eq!(unsafe { shield.apply(false) }, Some(0));
        assert_eq!(ours[0x60 / 4], 1);
    }

    #[test]
    fn the_flag_is_left_to_the_game_while_off() {
        let (mut players, player, _) = world();
        player[0x50 / 4] = 0x80;
        assert_eq!(unsafe { players.apply(false) }, None);
        assert_eq!(player[0x50 / 4], 0x80);
    }
}

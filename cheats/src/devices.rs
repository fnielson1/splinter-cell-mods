//! The wall mines and motion sensors, which do not ask whether a pawn is
//! invisible. Each has a setting that can keep the players from setting it off
//! while guards still do.
//!
//! A mine compares a player's speed with its class's default threshold, which it
//! copies over its own first. For a guard it works one out from the guard's
//! speed, so only the default is raised. A motion sensor is set one by one.

use crate::game::{pointer, word, Game, INDEX, NAME};

/// Faster than anything moves.
const TOO_FAST: f32 = 1_000_000.0;
/// Where in a class object the values its objects start with are, and their size.
const DEFAULTS: usize = 0x29C;
/// The mine's own defaults for its detection radius and height, checked before
/// its threshold is written.
const MINE_RADIUS: u32 = 200;
const MINE_HEIGHT: u32 = 100;
/// What a motion sensor's `eDetectionType` watches for.
const ANYONE: u8 = 0;
const GUARDS: u8 = 1;
const PLAYERS: u8 = 2;

/// One setting that was changed, and what it was.
#[derive(Clone, Copy)]
struct Change {
    /// The object the setting belongs to, its place in the object array, and the
    /// name number of its class, to tell it from a later object in the same place.
    object: usize,
    index: u32,
    class: u32,
    /// Where the setting is.
    at: usize,
    original: Value,
    unseen: Value,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Value {
    Byte(u8),
    Int(i32),
    Float(f32),
}

impl Value {
    unsafe fn write(self, at: *mut u8) {
        match self {
            Value::Byte(v) => at.write(v),
            Value::Int(v) => at.cast::<i32>().write_unaligned(v),
            Value::Float(v) => at.cast::<f32>().write_unaligned(v),
        }
    }
}

/// Where the variables are, for the devices the current map has loaded.
#[derive(Clone, Copy, Default)]
struct Layout {
    mine: Option<Mine>,
    sensor: Option<Sensor>,
}

#[derive(Clone, Copy)]
struct Mine {
    /// The name numbers of `EWallMine` and of `Class`.
    name: u32,
    class: u32,
    radius: usize,
    height: usize,
    threshold: usize,
}

#[derive(Clone, Copy)]
struct Sensor {
    /// The name number of `EMotionSensor`.
    name: u32,
    kind: usize,
    threshold: usize,
}

impl Layout {
    unsafe fn read(game: &Game) -> Layout {
        let offset = |class: u32, name: &str, kind: &str| {
            game.offset(class, game.name_number(name)?, game.name_number(kind)?)
        };
        let mine = game.name_number("EWallMine").and_then(|name| {
            Some(Mine {
                name,
                class: game.name_number("Class")?,
                radius: offset(name, "DetectionRadius", "IntProperty")?,
                height: offset(name, "DetectionHeight", "IntProperty")?,
                threshold: offset(name, "MovementThreshold", "IntProperty")?,
            })
        });
        let sensor = game.name_number("EMotionSensor").and_then(|name| {
            Some(Sensor {
                name,
                kind: offset(name, "eDetectionType", "ByteProperty")?,
                threshold: offset(name, "DetectionThreshold", "FloatProperty")?,
            })
        });
        Layout { mine, sensor }
    }
}

/// The setting of this object to change, if it is one of the two: where it is,
/// what it is and what keeps the players unnoticed. Also the name number of the
/// object's class.
unsafe fn setting(game: &Game, layout: &Layout, object: *const u8) -> Option<(u32, usize, Value, Value)> {
    if let Some(mine) = layout.mine {
        if word(object, NAME) == mine.name && game.is_a(object, mine.class) {
            let defaults = pointer(object, DEFAULTS);
            let size = word(object, DEFAULTS + 4) as usize;
            let ours = !defaults.is_null()
                && size >= mine.threshold + 4
                && word(defaults, mine.radius) == MINE_RADIUS
                && word(defaults, mine.height) == MINE_HEIGHT;
            return ours.then(|| {
                let now = word(defaults, mine.threshold) as i32;
                (mine.class, defaults as usize + mine.threshold, Value::Int(now), Value::Int(TOO_FAST as i32))
            });
        }
    }
    let sensor = layout.sensor.filter(|sensor| game.is_a(object, sensor.name))?;
    let (at, original, unseen) = match object.add(sensor.kind).read() {
        ANYONE => (sensor.kind, Value::Byte(ANYONE), Value::Byte(GUARDS)),
        // it watches nobody else, so nothing is to set it off
        PLAYERS => {
            let now = object.add(sensor.threshold).cast::<f32>().read_unaligned();
            (sensor.threshold, Value::Float(now), Value::Float(TOO_FAST))
        }
        _ => return None,
    };
    Some((sensor.name, object as usize + at, original, unseen))
}

/// Keeps the mines and sensors from noticing the players while asked to.
#[derive(Default)]
pub struct Devices {
    layout: Layout,
    changes: Vec<Change>,
    wait: u32,
    count: usize,
}

/// How many frames pass between looks for devices.
const LOOK_EVERY: u32 = 30;

impl Devices {
    /// Times the looks by a frame number both co-op copies count alike, so that
    /// they find new objects in the same frame. Call before `apply`.
    pub fn follow(&mut self, frame: u32) {
        self.wait = (LOOK_EVERY - frame % LOOK_EVERY) % LOOK_EVERY;
    }

    /// Call once per frame. Gives the number of devices changed when that changes.
    /// Turning it off puts every setting back.
    ///
    /// # Safety
    /// Must run on the game's thread.
    pub unsafe fn apply(&mut self, game: &Game, on: bool) -> Option<usize> {
        if on {
            if self.wait == 0 {
                self.wait = LOOK_EVERY;
                self.look(game);
            }
            self.wait -= 1;
        } else {
            self.wait = 0;
        }
        // the objects go when the map is left
        self.changes.retain(|c| {
            let object = c.object as *const u8;
            game.alive(c.index, object) && game.is_a(object, c.class)
        });
        for change in &self.changes {
            let value = if on { change.unseen } else { change.original };
            value.write(change.at as *mut u8);
        }
        if !on {
            self.changes.clear();
        }
        let count = self.changes.len();
        (count != self.count).then(|| {
            self.count = count;
            count
        })
    }

    unsafe fn look(&mut self, game: &Game) {
        if self.layout.mine.is_none() || self.layout.sensor.is_none() {
            self.layout = Layout::read(game);
        }
        for &object in game.objects() {
            if object.is_null() || self.changes.iter().any(|c| c.object == object as usize) {
                continue;
            }
            if let Some((class, at, original, unseen)) = setting(game, &self.layout, object) {
                let index = word(object, INDEX);
                self.changes.push(Change { object: object as usize, index, class, at, original, unseen });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{address, World};

    const KIND: usize = 0x60;
    const THRESHOLD: usize = 0x64;
    const RADIUS: usize = 0x68;
    const HEIGHT: usize = 0x6C;

    /// The mine class's defaults, sensors for anyone, for guards and for players,
    /// and something else.
    struct Made {
        defaults: &'static mut [u32],
        sensors: Vec<&'static mut [u32]>,
    }

    fn world() -> (Game, Made) {
        let mut w = World::default();
        let names = [
            "EWallMine", "EMotionSensor", "Class", "IntProperty", "ByteProperty", "FloatProperty",
            "MovementThreshold", "DetectionRadius", "DetectionHeight", "eDetectionType", "DetectionThreshold", "Actor",
        ];
        let [mine, sensor, class, int, byte, float, movement, radius, height, kind, threshold, other] =
            names.map(|text| w.name(text));
        let class_class = address(w.object(class, 0, 0));
        let mine_class = w.object(mine, class_class, 0);
        let defaults = vec![0u32; 32].leak();
        defaults[KIND / 4] = 125;
        defaults[RADIUS / 4] = MINE_RADIUS;
        defaults[HEIGHT / 4] = MINE_HEIGHT;
        mine_class[DEFAULTS / 4] = address(defaults);
        mine_class[DEFAULTS / 4 + 1] = 4 * 32;
        let mine_class = address(mine_class);
        let sensor_class = address(w.object(sensor, 0, 0));
        let other_class = address(w.object(other, 0, 0));
        for (name, property_kind, owner, offset) in [
            (movement, int, mine_class, KIND),
            (radius, int, mine_class, RADIUS),
            (height, int, mine_class, HEIGHT),
            (kind, byte, sensor_class, KIND),
            (threshold, float, sensor_class, THRESHOLD),
        ] {
            let class = address(w.object(property_kind, 0, 0));
            w.property(name, class, owner, offset);
        }
        let mut sensors = Vec::new();
        for (class, value) in [(sensor_class, 0), (sensor_class, 1), (sensor_class, 2), (other_class, 7)] {
            let object = w.object(other, class, 0);
            object[KIND / 4] = value;
            object[THRESHOLD / 4] = 0.5f32.to_bits();
            sensors.push(object);
        }
        (w.game(), Made { defaults, sensors })
    }

    fn settings(made: &Made) -> (u32, Vec<(u32, f32)>) {
        let sensors = made.sensors.iter().map(|o| (o[KIND / 4], f32::from_bits(o[THRESHOLD / 4]))).collect();
        (made.defaults[KIND / 4], sensors)
    }

    #[test]
    fn players_are_unnoticed_while_on_and_every_setting_is_put_back() {
        let (game, made) = world();
        let before = settings(&made);
        let mut devices = Devices::default();
        assert_eq!(unsafe { devices.apply(&game, true) }, Some(3));
        let (mines, sensors) = settings(&made);
        assert_eq!(mines, TOO_FAST as u32);
        assert_eq!(sensors[0], (GUARDS as u32, 0.5));
        assert_eq!(sensors[1], (1, 0.5), "watches guards only already");
        assert_eq!(sensors[2], (PLAYERS as u32, TOO_FAST), "guards are not to start setting it off");
        assert_eq!(sensors[3], (7, 0.5));
        assert_eq!(unsafe { devices.apply(&game, false) }, Some(0));
        assert_eq!(settings(&made), before);
    }

    #[test]
    fn defaults_that_are_not_a_mine_s_are_left_alone() {
        let (game, made) = world();
        made.defaults[RADIUS / 4] = 0;
        let mut devices = Devices::default();
        unsafe { devices.apply(&game, true) };
        assert_eq!(made.defaults[KIND / 4], 125);
    }
}

//! Every variable of an object and its script state, as text, to find out what
//! the game keeps where (the `props` command of remote control).

use super::{natives, pointer, word, World, CLASS, NAME, OUTER, SUPER};
use std::fmt::Write as _;

/// `Object.GetStateName`'s number.
const GET_STATE_NAME: usize = 284;

impl World {
    unsafe fn label(&self, object: *const u8) -> String {
        match object.is_null() {
            true => "None".into(),
            false => String::from_utf8_lossy(self.text(word(object, NAME))).into_owned(),
        }
    }

    /// The script state `object` is in.
    pub unsafe fn state_name(&self, object: *const u8) -> String {
        // the end of the arguments, and the byte the native looks at after it
        match natives::call(GET_STATE_NAME, object, &[0x16, 0, 0]) {
            Some(name) => String::from_utf8_lossy(self.text(name)).into_owned(),
            None => "?".into(),
        }
    }

    /// The object called `name`, whatever it is. Slow.
    unsafe fn named_object(&self, name: &str) -> Option<*const u8> {
        Self::items(self.objects)
            .iter()
            .copied()
            .find(|&o| !o.is_null() && self.text(word(o, NAME)).eq_ignore_ascii_case(name.as_bytes()))
    }

    /// Sets the yes-or-no variable `variable` of the object called `name`, to
    /// test with. Slow.
    pub unsafe fn set_named(&self, name: &str, variable: &str, on: bool) -> Result<(), String> {
        let object = self.named_object(name).ok_or_else(|| format!("nothing is called '{name}'"))?;
        let mut class = pointer(object, CLASS);
        while !class.is_null() {
            let found = Self::items(self.objects).iter().copied().find(|&p| {
                !p.is_null()
                    && pointer(p, OUTER) == class
                    && self.text(word(p, NAME)) == variable.as_bytes()
                    && self.text(word(pointer(p, CLASS), NAME)) == b"BoolProperty"
            });
            if let Some(found) = found {
                let at = word(found, super::PROPERTY_OFFSET) as usize;
                let (now, mask) = (word(object, at), word(found, super::BOOL_MASK));
                let then = if on { now | mask } else { now & !mask };
                object.cast_mut().add(at).cast::<u32>().write_unaligned(then);
                return Ok(());
            }
            class = pointer(class, SUPER);
        }
        Err(format!("'{name}' has no yes-or-no variable '{variable}'"))
    }

    /// A line for each variable of the object called `name`, by the class that
    /// declares it. Slow.
    pub unsafe fn properties(&self, name: &str) -> Result<String, String> {
        let object = self.named_object(name).ok_or_else(|| format!("nothing is called '{name}'"))?;
        let mut class = pointer(object, CLASS);
        let mut text = format!("{} class {} state {}\n", self.label(object), self.label(class), self.state_name(object));
        while !class.is_null() && self.label(class) != "Object" {
            let mut own: Vec<*const u8> = Self::items(self.objects)
                .iter()
                .copied()
                .filter(|&p| !p.is_null() && pointer(p, OUTER) == class)
                .filter(|&p| self.text(word(pointer(p, CLASS), NAME)).ends_with(b"Property"))
                .collect();
            own.sort_by_key(|&p| word(p, super::PROPERTY_OFFSET));
            for property in own {
                let kind = self.label(pointer(property, CLASS));
                let at = word(property, super::PROPERTY_OFFSET) as usize;
                let value = match kind.as_str() {
                    "BoolProperty" => ((word(object, at) & word(property, super::BOOL_MASK) != 0) as u8).to_string(),
                    "ByteProperty" => (*object.add(at)).to_string(),
                    "IntProperty" => (word(object, at) as i32).to_string(),
                    "FloatProperty" => f32::from_bits(word(object, at)).to_string(),
                    "NameProperty" => String::from_utf8_lossy(self.text(word(object, at))).into_owned(),
                    "ObjectProperty" | "ClassProperty" => self.label(pointer(object, at)),
                    // vectors and rotators are three words; others show their start
                    "StructProperty" => {
                        let [a, b, c] = [0, 4, 8].map(|i| word(object, at + i));
                        format!("{a:08x} {b:08x} {c:08x}")
                    }
                    "ArrayProperty" => format!("{} entries", word(object, at + 4) as i32),
                    _ => format!("{:08x}", word(object, at)),
                };
                let _ = writeln!(
                    text,
                    "{}.{} {} +{at:x} = {value}",
                    self.label(class),
                    self.label(property),
                    kind.trim_end_matches("Property"),
                );
            }
            class = pointer(class, SUPER);
        }
        Ok(text)
    }
}

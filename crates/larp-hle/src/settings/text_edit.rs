use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MAPVK_VK_TO_VSC, MapVirtualKeyW, ToUnicode, VK_CAPITAL, VK_CONTROL, VK_MENU,
    VK_SHIFT,
};

const CHARACTERS: &str =
    "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ ._-,+=:/\\%#;[](){}!@&'~";
const MAX_LENGTH: usize = 1024;

pub(super) struct TextEdit {
    pub(super) option: TextOption,
    pub(super) value: String,
    character: usize,
}

#[derive(Clone, Copy)]
pub(super) enum TextOption {
    Startup(usize),
    Menu(usize),
}

impl TextEdit {
    pub(super) fn new(option: TextOption, value: String) -> Self {
        Self {
            option,
            value,
            character: 0,
        }
    }

    pub(super) fn character(&self) -> char {
        char::from(CHARACTERS.as_bytes()[self.character])
    }

    pub(super) fn cycle(&mut self, forward: bool) {
        let count = CHARACTERS.len();
        self.character = (self.character + if forward { 1 } else { count - 1 }) % count;
    }

    pub(super) fn append(&mut self) {
        if self.value.len() < MAX_LENGTH {
            self.value.push(self.character());
        }
    }

    /// Decode newly pressed keys using the current Windows keyboard layout.
    /// The caller invokes this only while a settings text field is open.
    pub(super) fn keyboard(&mut self, before: [u64; 4], now: [u64; 4]) -> bool {
        if before == now {
            return false;
        }
        let held = |key: usize| now[key / 64] >> (key % 64) & 1 != 0;
        let pressed = |key: usize| held(key) && before[key / 64] >> (key % 64) & 1 == 0;
        let mut changed = false;
        if pressed(0x08) {
            self.value.pop();
            changed = true;
        }
        if pressed(0x2e) {
            self.value.clear();
            changed = true;
        }
        let mut state = std::array::from_fn::<_, 256, _>(|key| if held(key) { 0x80 } else { 0 });
        for (vk, left, right) in [
            (VK_SHIFT, 0xa0, 0xa1),
            (VK_CONTROL, 0xa2, 0xa3),
            (VK_MENU, 0xa4, 0xa5),
        ] {
            state[usize::from(vk)] |= state[left] | state[right];
        }
        // SAFETY: this reads the Caps Lock state without altering it.
        state[usize::from(VK_CAPITAL)] |= unsafe { GetKeyState(i32::from(VK_CAPITAL)) as u8 & 1 };
        for key in (0x20..=0xfe).filter(|&key| pressed(key)) {
            let mut output = [0u16; 8];
            // SAFETY: state has the 256 entries required by ToUnicode and output
            // has the specified length. Bit 2 keeps the system key state unchanged.
            let count = unsafe {
                let scan = MapVirtualKeyW(key as u32, MAPVK_VK_TO_VSC);
                ToUnicode(
                    key as u32,
                    scan,
                    state.as_ptr(),
                    output.as_mut_ptr(),
                    output.len() as i32,
                    4,
                )
            };
            if count > 0 {
                for ch in char::decode_utf16(output[..count as usize].iter().copied()).flatten() {
                    if !ch.is_control() && self.value.len() + ch.len_utf8() <= MAX_LENGTH {
                        self.value.push(ch);
                        changed = true;
                    }
                }
            }
        }
        changed
    }
}

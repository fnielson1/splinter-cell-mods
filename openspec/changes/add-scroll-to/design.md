- A list keeps the number of rows it shows at + 0xA0 and the first of them at + 0xA2.
- Scrolling is done with the mouse wheel, as a player would, so the game keeps its own state.
- The game sends the wheel to the control used last, and a slider takes it as a change of value. A list's scrollbar is
  therefore clicked before the wheel is turned. The mods' settings need no click: SplinterAPI takes the wheel over them.
- The wheel hook uses the window's cursor position. The mouse-move hook it used before only heard moves over controls.

# Tasks

## 1. Prove the approach

- [x] 1.1 Build two and a half rows with a copied scrollbar and three test sliders; verify in game that scrolling by
      mouse and arrow keys changes the rows' names and values. If it cannot be done, stop and revise with the user.
- [x] 1.2 Find how to move a widget at run time; verify in game that a slider and a checkbox can be moved off screen
      and back and still work. If it cannot be found, stop and ask the user.

## 2. Area and layout

- [x] 2.1 Build the area in the menu file, holding Mouse Sensitivity, the mod settings and Invert Mouse, with a
      scrollbar only when they do not fit; verify page tests for zero, one and several mod settings, including pool counts and arrow-key links.
- [x] 2.2 Move rows to match the scroll position, by scrollbar and arrow keys; verify unit tests for every position, and
      in game that Mouse Sensitivity and Invert Mouse still work after scrolling.

## 3. Controls

- [x] 3.1 Allow several sliders, each bound to its own callbacks; verify unit tests, and in game with several.
- [x] 3.2 Add checkboxes; verify in game that state shows and mouse and keyboard changes reach the mod.
- [x] 3.3 Add buttons; verify in game that one press gives one callback.
- [x] 3.4 Append the new entries to the SDK table and raise the minor version; verify unit tests, and that the
      `MenuMouse.asi` built before this change still shows its slider.

## 4. Documentation and integration

- [x] 4.1 Update `README.md` and `INSTALL.txt` for the scrolling area and new controls; verify they match the game.
- [x] 4.2 With a test mod registering one of each control (slider, checkbox, button), check mouse and keyboard in single player and co-op from main
      and pause menus, then mission load, quit and exit; verify no crash events and that Versus is unaffected. Remove
      the test mod from the game folder afterwards.

Accepted as done with two combinations not run: the controls were not clicked or keyed from the co-op main menu (only
scrolled), and the solo pause menu was not run again after the co-op scrolling fix.

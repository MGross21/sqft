# The 3D preview

A look at the layout on screen, from above or on foot. Everything is still arranged and edited in 2D.

## How it works

`crates/web/src/draw/solid/` turns a plan and its furniture into triangles in Rust, next to the code that draws them in 2D. Both share their colours, the places where openings cut walls, and the guess at which built-in is a tub or a fridge, so the two views agree. Every piece is generated from its own width, depth, height and colour.

`crates/web/view3d/` shows those triangles with [three.js](https://threejs.org): `view.js` has the lights and the view from above, `walk.js` the walking, `floors.js` the floor patterns. The browser fetches it the first time someone switches to 3D.

`three.js` in that folder is a bundle of only the parts used, about 150 KB compressed. After changing which parts are needed, or to update it, edit and run `scripts/three.sh`.

## Good to know

- Plans carry no heights. Ceilings start at 250 cm, doors at 205 cm, and windows run from 85 to 210 cm. Ceiling and window heights can be changed and are remembered on the device.
- Plans do not say where north is, so the direction of the sun is a slider.
- Walls that are cut away and the missing ceiling still block the sun, so light only falls in through windows and doors.
- A frame is drawn only when something changes.
- Printing and saving a picture use the 2D plan.

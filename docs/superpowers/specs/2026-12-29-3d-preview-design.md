# 3D preview

## Intent

See a finished layout in three dimensions: how tall things feel, what blocks a window, where light falls. It is a preview, not an editor.

## Goals

- A 2D/3D switch on the results screen. 3D opens in Dollhouse: orbit, pan and zoom from above. Walk is a second button at eye level.
- Walls are full height by default. "Cut away" lowers the ones nearest the camera, for looking into rooms they hide.
- Flipping or shuffling layouts updates the 3D view and keeps the camera where it is.
- Every kind, size and colour is generated from the same `Item` and tone as the 2D drawing, facing the same way.
- Windows are real holes with a frame, sill and glass, and sunlight falls through them.
- About 60 fps on integrated graphics, and nothing drawn while idle.

## Non-goals

Dragging, turning, taping or editing in 3D. Photorealism. Downloaded furniture models. Saving a compass direction or window types in the plan.

## Anti-goals

2D must not get slower or heavier: three.js loads only when 3D is first opened. Without WebGL 2 the 2D view keeps working and 3D says why it cannot open.

## Approaches

- **Rust builds the shapes, three.js shows them (chosen).** Shapes sit beside the 2D drawings, share their colours and can be tested natively. Costs about 150 KB compressed, loaded on demand.
- **Everything in JavaScript, as in the spike.** Quickest, but duplicates colours, sizes and wall cutting in a second language.
- **A Rust renderer.** One language, but shadows, camera controls and lighting would have to be built or pulled in, for a larger download.

## Decided by the owner

3D is a preview and moving things stays in 2D. Full walls. Everything else follows the recommendation.

## Calls made here

- Ceiling 250 cm, doors 205 cm, windows from 85 to 210 cm. Ceiling and window heights can be changed in the 3D view and are remembered on the device.
- The sun is a slider, since plans carry no north.
- Walk works with drag and WASD or arrows, and on touch with drag to look and tap the floor to go there.
- three.js is pinned and served from the site itself, since pictures stay on the device and pages need same-origin files for threads.
- Known spike faults to fix: dark ceilings in Walk, small gaps at wall joins.

## Left to the builder

Mesh format between Rust and JavaScript, module layout, exact light levels.

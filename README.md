<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/logo-dark.svg">
    <img src="./assets/logo-light.svg" alt="sqft" width="380">
  </picture>
</h1>

<p align="center">
See how your furniture fits before you move.
</p>

<p align="center">
  <a href="https://mgross21.github.io/sqft/"><b>Open sqft</b></a>
</p>

<p align="center">
  <img src="./assets/demo.gif" alt="A hand-drawn 1954 floor plan is redrawn, its width is corrected, and it is furnished in several different ways" width="100%">
</p>

Give it a screenshot of a floor plan and a list of what you own. It redraws the apartment to scale and finds arrangements that look good and leave you room to move.

## Use

| 1. Drop in a floor plan | 2. Add your furniture | 3. Flip through layouts |
| :---: | :---: | :---: |
| <img src="./assets/plan.png" alt="The redrawn plan next to the original picture"> | <img src="./assets/furniture.png" alt="The furniture picker"> | <img src="./assets/layouts.png" alt="A furnished two-bedroom apartment with other layouts below it"> |
| A screenshot from a listing is fine. If a length looks off, click it and type the real one. | Pick from the list and set the size, or take a photo for an estimate. | Use the arrow keys, or Shuffle for new ideas. Drag a piece where you want it and tape it down to keep it there. Switch to 3D to look at it from above or walk through. |

No floor plan yet? Start from a sample apartment or draw your own.

There is nothing to install and no account. Your pictures stay on your device.

## Good to know

- Check the plan's size before you trust a tight fit. When the picture has no measurements, sqft estimates the scale from the doors.
- The 3D preview guesses ceiling and window heights, because floor plans do not show them. Set yours under Walls and light.
- Sizes from photos are estimates, often within 20% but sometimes far off. Measure anything that has to squeeze in.

## Run it yourself

With [Nix](https://nixos.org/download/):

```bash
git clone https://github.com/MGross21/sqft && cd sqft
nix develop -c just dev
```

How it works: [arranging furniture](./docs/layout.md), [reading floor plans](./docs/plan-reader.md), [measuring photos](./docs/photo.md), [the 3D preview](./docs/preview.md).

# How a photo becomes a size

`crates/engine/src/photo/` finds the furniture in one photo and estimates its width, depth and height. A detector names each piece and boxes it. A depth network gives distances in metres. A box standing on the floor is then fitted to the outline, the distances and the usual sizes of each kind, and the kind that fits best wins. Beds take the nearest listed mattress size.

## Accuracy

Error in percent, as median / worst, for the whole pipeline choosing the kind itself. "Default" is the first listed size of the detected kind.

| Photos | Method | Width | Depth | Height |
| --- | --- | --- | --- | --- |
| SUN RGB-D, 51 | Measured | 17 / 79 | 10 / 100 | 7 / 124 |
| | Without usual sizes | 13 / 59 | 15 / 140 | 8 / 121 |
| | Default | 23 / 140 | 10 / 106 | 11 / 114 |
| ARKitScenes validation, 41 | Measured | 17 / 170 | 11 / 101 | 10 / 75 |
| | Without usual sizes | 20 / 172 | 15 / 151 | 13 / 69 |
| | Default | 11 / 225 | 14 / 109 | 15 / 160 |

Measuring is only a modest gain over the default size. Over all three dimensions the average error falls by about a fifth against the default of the detected kind. The typical error hardly changes (11% against 12% on SUN RGB-D, 13% against 14% on ARKitScenes); most of the gain is in fewer large misses. If the user corrects the kind first, its default size still does slightly worse than measuring on SUN RGB-D (12%) but better on ARKitScenes (10%). Treat every result as a starting point to check with a tape measure.

The right kind was chosen in 42 of 51 and 27 of 41 photos. The fit was tuned on 49 other ARKitScenes photos, though all sets were looked at during development. The depth network was trained on ARKitScenes, so SUN RGB-D is the fairer test. Eight ordinary photos of IKEA products from Wikimedia Commons did worse: median error 21%, 8% and 16%, with the right kind in four.

Known weak spots: sofas and tables seen end-on come out too short, wide armchairs pass for loveseats, bookcases and wardrobes pass for dressers, heights drift when the floor is hidden, and only US bed sizes are listed.

## Taking the photo

- Stand back until the whole piece and some floor around it are visible.
- Shoot from a corner so the front and one side both show.
- Hold the phone at chest height or above and do not zoom.
- Use the original file: cropping and messaging apps remove the lens data and shift the centre.
- Clear away chairs, blankets and anything else in front.

## Models

| File | Model | Size | Licence |
| --- | --- | --- | --- |
| `models/furniture.onnx` | [D-FINE-S, Objects365](https://huggingface.co/onnx-community/dfine_s_obj365-ONNX) | 21 MB | Apache-2.0 |
| `crates/engine/models/depth.onnx` | [MoGe-2 ViT-S](https://huggingface.co/microsoft/moge-2-vits-normal), trimmed and quantised | 37 MB | CC BY-NC-SA 4.0 |
| `models/text-recognition.rten` (plans, not photos) | [ocrs](https://huggingface.co/robertknight/ocrs) | 10 MB | CC BY-SA 4.0 |

`scripts/models.sh` downloads the first and last. Nobody hosts the depth network in this form, so `uv run scripts/export-moge.py WORKDIR crates/engine/models/depth.onnx` rebuilds it from the official weights. Depth Anything V2 Metric (Small) was tried and lost: 16% average error against 13% on SUN RGB-D when told the right kind.

In a browser on one thread both networks take about 10 s on a busy laptop (2 s and 8 s) and up to 215 MB of memory.

**The depth network is for non-commercial use only, and so is anything that ships it.** This model was made using the Waymo Open Dataset, provided by Waymo LLC under the Waymo Dataset License Agreement for Non-Commercial Use, available at waymo.com/open/terms, and your access and use of such work are governed by the terms and conditions therein.

## Test photo

`crates/engine/tests/photos/table.jpg` is a reduced copy of [IKEA Lack](https://commons.wikimedia.org/wiki/File:IKEA_Lack.jpg) by Juhan Sonin, CC BY 3.0. The table is 55 × 55 × 45 cm.

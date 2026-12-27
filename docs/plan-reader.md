# How a picture becomes a plan

`crates/engine/src/read.rs` turns a picture of a floor plan into walls, openings, rooms and a scale.

1. A small network (1.7 million weights, 1.8 MB) labels every pixel: wall, door, window, passage, room, fixture, text. It looks twice, first at the whole picture to find and straighten the plan, then closely at the plan itself.
2. Wall pixels become straight walls that share corners. Doors and windows are set into them.
3. Gaps through which a room would leak outdoors are closed.
4. The text recogniser from [ocrs](https://github.com/robertknight/ocrs) reads the pieces the network marked as text: room names, sizes and areas.
5. The scale starts from door widths and moves to the value most printed sizes agree on: room sizes, dimension lines and floor areas. `Reading::scale` says whether it came from `Dimensions`, `Doors` or is only a `Guess`.
6. Rooms are named from the text, otherwise from fixtures and shape.

Pictures that do not look like a floor plan are refused.

## Accuracy

**Scale**, on 24 real plans that state a size, as the error in length:

| Scale from | Plans | Median | Within 10% | Worst |
| --- | --- | --- | --- | --- |
| Printed sizes | 18 | 3% | 17 | 38%, a drawing of one bathroom |
| Doors | 5 | 4% | 4 | 20%, sizes written by hand |
| Guess | 1 | 58% | 0 | 58%, one room with sizes between its furniture |
| All | 24 | 4% | 21 | 58% |

Another 26 plans state no size that could be checked. Nine of those had only a guess to go by.

**Layout**, on 100 plans of the CubiCasa5k test split:

| | Precision | Recall |
| --- | --- | --- |
| Rooms, half shared | 69% | 64% |
| Rooms, three quarters shared | 53% | 49% |
| Doors | 62% | 60% |
| Windows | 61% | 51% |

Rooms count as found when they overlap the annotated room by the given share of their union. Many of these pictures show one flat cut out of a building, and parts of the neighbours that get read count as errors. The network never trained on them, but a quarter of them were used to check changes to the rest of the reader.

**Refusals**: all 26 photos, a chart, a table and a page of text were refused, and none of the 50 real floor plans.

**Time**: about 0.7 s per picture on six threads of a 2019 laptop (i7-9750H). In a browser 1500-pixel pictures take about 1.1 s on the same laptop, or 3.5 s without threads.

Threads in a browser need two response headers that GitHub Pages cannot send, so `crates/web/sw.js` adds them, which reloads the page once on the first visit. `scripts/threads.sh` builds the threaded worker next to the plain one, and `worker.js` picks the plain one wherever threads are missing.

The 50 real plans come from ordinary listings and cannot be shipped. All of them were looked at while tuning, so expect somewhat worse on new ones.

Known weak spots:

- 3D renders come out with missing or extra walls. Check them closely.
- Handwritten sizes are not read, so the scale then comes from doors.
- Close-ups of a single small room can be read far too large.
- Walls at odd angles and round walls are often cut short or left open.
- Several floors in one picture come out as one plan.
- Only English room names are understood.

## Training

The network learns from two sources, mixed 60 to 40:

- Layouts from ResPlan, drawn afresh each time by `draw.py` in random styles, with furniture, text, dimension lines and scanning damage.
- Real plans from the CubiCasa5k training split, labelled by `cubicasa.py` from its annotations.

The shipped weights took 95 minutes on an RTX 2070. To train again, put `ResPlan.pkl` and `cubicasa5k.zip` from the links below in a folder outside the repository, and run there:

```bash
uv venv && uv pip install torch numpy opencv-python-headless shapely skia-python onnx rten-convert
source .venv/bin/activate
T=path/to/sqft/training/plan-reader
python $T/prepare.py ResPlan.pkl plans.bin
python $T/cubicasa.py cubicasa5k.zip train train.pack
python $T/cubicasa.py cubicasa5k.zip val val.pack
python $T/preview.py plans.bin preview.png 1
python $T/train.py plans.bin long.pt --real train.pack --check val.pack --minutes 95 --batch 16 --half
python $T/export.py long.pt plan-reader.onnx
rten-convert plan-reader.onnx plan-reader.rten
```

Leave out `--half` on GTX 16xx cards. To compare models on your own pictures, which writes a drawing of each result:

```bash
PLAN_MODEL=plan-reader.rten cargo run --release -p sqft-engine --example read -- OUT_DIR PICTURE...
```

## Licences

| Used | By | Licence |
| --- | --- | --- |
| [ResPlan](https://github.com/m-agour/ResPlan) layouts | The ResPlan Authors | CC BY 4.0 |
| [CubiCasa5k](https://zenodo.org/records/2613548) plans | Ahti Kalervo, Juha Ylioinas, Markus Häikiö, Antti Karhu, Juho Kannala | CC BY-NC-SA 4.0 |
| [ocrs](https://huggingface.co/robertknight/ocrs) text recognition model | Robert Knight | CC BY-SA 4.0 |

**`crates/engine/models/plan-reader.rten` is for non-commercial use only.** It was trained on CubiCasa5k and is shared under the same licence, CC BY-NC-SA 4.0. The sources of the test pictures are in `crates/engine/tests/plans/SOURCES.md`.

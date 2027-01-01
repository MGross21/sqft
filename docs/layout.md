# How furniture gets arranged

`crates/engine/src/solve/` takes a plan and a list of furniture and returns arrangements. It is simulated annealing over states that are always physically valid: nothing ever overlaps, stands in a wall, or blocks a door swing.

## What makes a layout good

The cost follows the interior-design guidelines formalised by Merrell et al. and Yu et al., with distances from common designer rules of thumb.

| Term | Rule |
| --- | --- |
| Clearance | 30 to 38 in to open drawers and use a desk, 24 in beside a bed, 30 to 36 in around a dining table, 36 in in front of kitchen counters |
| Grouping | Coffee table 16 in from the sofa, nightstands at the headboard, chairs at their table, rug centred under the coffee table. The TV faces the seating from 1.1 to 2.4 times the stand's width with nothing in between, which outweighs every other preference, and armchairs turn towards it, at 45 degrees where that helps |
| Position | Backs to a real wall rather than an open passage, no awkward slivers, beds and sofas centred, desks and plants near windows, tall pieces away from them |
| Rooms | Beds in bedrooms, dining near the kitchen, nothing in bathrooms or closets |
| Off limits | Nothing across an opening to a hall, no sofa or bed right beside a door, no bed within 1 m of the stove or counter. Each costs more than any preference but less than leaving a main piece out, so a home too small for it still gets furnished |
| Flow | Every doorway and piece reachable through a 24 in gap, and preferably along a 32 in path |
| Openness | As much connected, comfortably walkable floor as possible |
| Balance | Visual weight spread across each room |
| Outlook | A bed that sees the door without pointing at it, no window straight behind or in front of a TV or behind a desk chair, no tall piece or sofa back in front of the entrance |

The owner can shift these. "Wide paths" widens the 24 in gap of Flow to 36 in, "Open floor" makes Openness count 2.5 times as much, and "Quiet desk" keeps the desk out of living and dining rooms and triples the weight of glare on its screen. On the three test homes, six seeds each, wide paths took pieces and doors without a 36 in path from 50 to 0.

Outlook has small weights, so it only settles a choice between layouts that are otherwise alike. When it was added, on the 96 apartments below solved with two seeds each, beds in line with the door went from 18 to 0 and TVs with likely glare from 19 to 6, while average walkway, comfort, balance and openness scores each moved by less than 0.1 points out of 100.

Since the furniture always covers the same floor, "more space" can only mean more usable space. Openness therefore measures the largest connected area a person can walk, not the total floor minus the furniture.

## Why it is fast

- Wall, window and clearance checks are constant-time lookups in summed-area tables, and the distance to the nearest wall is precomputed in four directions.
- Walkability runs on every surviving candidate. The floor is one bit per 10 cm cell, furniture is stamped with row masks, and connected areas come from a single union-find pass over runs of set bits.
- A move rescores only the pieces it can affect. A test checks that this always equals scoring everything from scratch.
- The acceptance threshold is drawn before scoring, so most bad moves are rejected before the expensive terms are computed, without changing the outcome.
- Moves know the domain: slide to a wall, sit beside a partner, carry a whole group along, swap two pieces, evict and rehome whatever is in the way.

Each annealing cycle ends in one finished layout. The browser runs one solver per core with different seeds until the best score has stopped rising for 1.5 seconds, for 10 seconds at most, then picks layouts that score well and differ visibly from each other.

## Results

On 96 real apartments from ResPlan (35 to 130 m² of living space, 16 to 27 pieces each), one core working for 1.5 seconds placed every piece in every home. The median score was 88 out of 100, and the 5th percentile was 80. Throughput was 49 to 121 thousand candidate layouts per second per core on a Core i7-9750H laptop (native build). These figures predate the off-limits rules, 45 degree armchairs and stricter living room grouping, which lower scores by a few points.

`cargo run --release --example arrange -- crates/engine/tests/homes/one-bed.json out.svg` draws the result for a home.

## Sources

- Merrell, Schkufza, Li, Agrawala, Koltun. [Interactive Furniture Layout Using Interior Design Guidelines](https://doi.org/10.1145/2010324.1964982). SIGGRAPH 2011.
- Yu, Yeung, Tang, Terzopoulos, Chan, Osher. [Make it Home: Automatic Optimization of Furniture Arrangement](https://doi.org/10.1145/2010324.1964981). SIGGRAPH 2011.
- Clearances: [Apartment Therapy](https://www.apartmenttherapy.com/living-room-layouts-the-ideal-measurements-for-everything-in-the-room-206734), [Homes & Gardens](https://www.homesandgardens.com/interior-design/living-rooms/a-guide-to-living-room-clearances-measurements-and-spacing), [Homestyler](https://www.homestyler.com/article/ideas/walkway-width-guide-sofa-coffee-table-bed-and-door-clearances).
- Real floor plans: [ResPlan](https://github.com/m-agour/ResPlan), CC BY 4.0.

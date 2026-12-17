# Freeciv source and notices

CivCraft incorporates work from [Freeciv](https://www.freeciv.org/) and
its Civ2Civ3 ruleset. Freeciv is free software under the GNU General
Public License, version 2 or (at your option) any later version. The
[original license](COPYING.Freeciv) accompanies this distribution.
Upstream files retain their own notices and license options. Freeciv
is provided without warranty, including any implied warranty of
merchantability or fitness for a particular purpose.

## Credits and sources

- Freeciv — Copyright (C) 1996 A Kjeldberg, L Gregersen, P Unold.
- Copyright (C) 1996–2004 The Freeciv Project Team, 1996–2016 The Freeciv
  Project, 2004 The Freeciv Team, and 2020 The Freeciv Project contributors.
- Copyright (C) 2003 Per I. Mathisen and 2004 Marcelo J. Burda.
- See the [upstream contributors](https://www.freeciv.org/wiki/People),
  individual source headers and the [Freeciv distribution notice](https://github.com/freeciv/freeciv/blob/3efab1385e792dd367e955aee538bafd5ccadd05/doc/README).

## Changes by the CivCraft contributors

During November and December 2026, CivCraft contributors adapted Freeciv
mechanics for a single-player Rust engine. The dated commits record each
revision. Freeciv did not produce or endorse these modifications.

| Upstream source | CivCraft adaptation |
| --- | --- |
| utility/rand.c | Legacy campaign streams and reference vectors |
| server/generator/height_map.c and mapgen.c | Historical Genesis shore and resource algorithms, since replaced |
| common/aicore/cm.c and path_finding.c | Historical assignment search, since replaced, and remaining movement policies |
| ai/default | Threat assessment and escort planning |
| common/requirements.c, effects.c and achievements.c | Condition checks, effects and scoring |
| data/civ2civ3, data/default and data/nation | Earlier rulesets, include files and scripts, later adapted into compiled tables |

The original [ruleset source](https://github.com/freeciv/freeciv/tree/9ff184b6eb128ca636c7ad6269e27aa959600006/data/civ2civ3)
and the [later comparison revision](https://github.com/freeciv/freeciv/tree/3efab1385e792dd367e955aee538bafd5ccadd05)
are distinct. Some comparison fixtures record earlier versions. Follow
each fixture's own source metadata when reproducing its results.

## Current artwork and runtime

CivCraft does not load Freeciv artwork or launch a Freeciv server.
The original comparison checkout is optional and excluded from the build.
The desktop client reads game art from the player's installation and can
use CivCraft terrain. These notices grant no rights to third-party game
artwork, trademarks or separately supplied content.

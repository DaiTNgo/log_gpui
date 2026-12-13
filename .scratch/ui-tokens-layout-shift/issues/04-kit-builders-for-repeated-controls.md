# 04: `kit` builders for the controls every part builds by hand

**What to build:** 1,786 literal lengths sit outside `kit` against 48 token uses, because each part builds its own buttons, rows, fields and bars from `view()`. Moving numbers to tokens one by one at 1,786 places is slow and will drift again. Give `kit` the few builders the parts repeat, built from tokens, so a part states what a thing is and not its numbers.

**Blocked by:** 01

**Status:** claimed

Repeated by hand today (seen in the tally, to be confirmed while building):

- A small bar: fixed height 28, a top or bottom line, row, centered (11 places, see 02)
- A list row: height 26, horizontal padding, hover ground, selected ground (32 places)
- A text button and a primary button (height 22 to 28, radius 4 to 6, padding 8 to 14)
- A text field outside the view bar (height 26 to 30, radius 5 to 7); the view bar's field box from a63d845 is the model
- A chip / pill / count badge (radius 10, 11, 13)
- A key cap (10.5 pt, radius 3)
- A dialog / menu surface (radius 8, a line, a shadow)
- A section caption (11 pt, weight 600)

- [ ] Each of the above is one builder in `kit`, made only of tokens
- [ ] Each builder keeps its box the same size in every state (hover, pressed, on, disabled): the builders are where "no layout shift on hover" is kept
- [ ] No part is moved in this ticket beyond one use per builder as proof; tickets 05 to 10 move the parts

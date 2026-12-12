# 09: Colour math from one source

**What to build:** HSL to RGB, relative luminance, contrast and mixing exist once. In log_core the Palette and Search colour code share one implementation, which also fixes HSL conversion for negative hues. In log_nsh, ANSI colour readability and the kit's hover/tint mixing use nsh-core's `Hsla` (`luminance`, `contrast_ratio`, `mix`); only the "make it readable" stepping loop stays custom. Colours on screen do not change except where the negative-hue bug made them wrong.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] One copy of each colour function in log_core
- [ ] log_nsh's ANSI and kit colour helpers call nsh-core
- [ ] A test pins a few existing Palette and Search colours so nothing shifts unexpectedly

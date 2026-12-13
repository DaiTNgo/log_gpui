# 03: Open a copy of files already open goes to their Log Space

**What to build:** Open a copy of files whose Remote Copies a Static Log Space already reads does not read them from the Device again: the app goes to that Log Space and says so. Today the second read cuts the copy to zero and writes it again while the first Log Space still reads it through its Line Index, so its rows show the wrong text.

Decision (default taken, not confirmed by the user): go to the open Log Space, no second read. A fresh copy is asked for with the Log Space's own "read again", not by Open a copy.

When only some of the files picked are open, the ones not held yet are read and all of them open as a new Log Space; a copy that an open Log Space reads is never written over.

**Blocked by:** 02

**Status:** resolved

- [ ] Open a copy of one file that a Static Log Space already reads starts no transfer and shows that Log Space
- [ ] The note says the copy was already open, with the Log Space's name
- [ ] The same files in another order count as the same Log Space
- [ ] No Remote Copy read by an open Log Space is written while that Log Space is open
- [ ] After the Log Space is removed and its Undo is gone, Open a copy reads the file again
- [ ] Tests cover: already open, partly open, removed then opened again

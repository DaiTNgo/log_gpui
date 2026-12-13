//! The last lines of a file before Indexing gets there (task 3.3): a live
//! file opens at its newest line (L3), and Indexing a big file without the
//! lock takes seconds, so its last lines are read on their own first and
//! shown until Indexing reaches them. Their line numbers are known only then.


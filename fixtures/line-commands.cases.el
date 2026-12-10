((:name "move line up middle"
  :before "one\ntw▮o\nthree"
  :defuns (fiachetti/move-line-or-region-up)
  :command fiachetti/move-line-or-region-up)
 (:name "move line down middle"
  :before "one\ntw▮o\nthree\n"
  :defuns (fiachetti/move-line-or-region-down)
  :command fiachetti/move-line-or-region-down)
 (:name "move region up forward"
  :before "one\n◆two\nthr▮ee\nfour"
  :defuns (fiachetti/move-line-or-region-up)
  :command fiachetti/move-line-or-region-up)
 (:name "move region down backward"
  :before "one\ntw▮o\nthree\n◆four\nfive"
  :defuns (fiachetti/move-line-or-region-down)
  :command fiachetti/move-line-or-region-down)
 (:name "move first line up"
  :before "▮one\ntwo"
  :defuns (fiachetti/move-line-or-region-up)
  :command fiachetti/move-line-or-region-up)
 (:name "move last line down"
  :before "one\ntw▮o"
  :defuns (fiachetti/move-line-or-region-down)
  :command fiachetti/move-line-or-region-down)
 (:name "move last line without trailing newline down quirk"
  :before "one\ntw▮o\nthree"
  :defuns (fiachetti/move-line-or-region-down)
  :command fiachetti/move-line-or-region-down
  :diverge "fix: move a line onto a last line without trailing newline; expected \"one\\nthree\\ntw▮o\"")
 (:name "move region onto last line without trailing newline divergence"
  :before "one\n◆two\nthr▮ee\nfour"
  :defuns (fiachetti/move-line-or-region-down)
  :command fiachetti/move-line-or-region-down
  :diverge "fix: move region onto a last line without trailing newline")
 (:name "move empty line down"
  :before "one\n▮\ntwo\n"
  :defuns (fiachetti/move-line-or-region-down)
  :command fiachetti/move-line-or-region-down)
 (:name "move region ending at column zero up"
  :before "one\n◆two\n▮three\nfour"
  :defuns (fiachetti/move-line-or-region-up)
  :command fiachetti/move-line-or-region-up)
 (:name "move multibyte line up"
  :before "café\n😀▮x\nlast"
  :defuns (fiachetti/move-line-or-region-up)
  :command fiachetti/move-line-or-region-up)
 (:name "duplicate middle line keeps column"
  :before "one\ntw▮o\nthree"
  :defuns (fiachetti/duplicate-line)
  :command fiachetti/duplicate-line)
 (:name "duplicate last line with newline"
  :before "one\ntw▮o\n"
  :defuns (fiachetti/duplicate-line)
  :command fiachetti/duplicate-line)
 (:name "duplicate last line without newline"
  :before "one\ntw▮o"
  :defuns (fiachetti/duplicate-line)
  :command fiachetti/duplicate-line)
 (:name "duplicate empty buffer"
  :before "▮"
  :defuns (fiachetti/duplicate-line)
  :command fiachetti/duplicate-line)
 (:name "open line below first line mid-line"
  :before "al▮pha\nbeta"
  :defuns (fiachetti/open-line-below)
  :command fiachetti/open-line-below)
 (:name "open line below middle line mid-line"
  :before "alpha\nbe▮ta\ngamma"
  :defuns (fiachetti/open-line-below)
  :command fiachetti/open-line-below)
 (:name "open line below last line mid-line"
  :before "alpha\nbe▮ta"
  :defuns (fiachetti/open-line-below)
  :command fiachetti/open-line-below)
 (:name "open line above first line mid-line"
  :before "al▮pha\nbeta"
  :defuns (fiachetti/open-line-above)
  :command fiachetti/open-line-above)
 (:name "open line above middle line mid-line"
  :before "alpha\nbe▮ta\ngamma"
  :defuns (fiachetti/open-line-above)
  :command fiachetti/open-line-above)
 (:name "open line above last line mid-line"
  :before "alpha\nbe▮ta"
  :defuns (fiachetti/open-line-above)
  :command fiachetti/open-line-above)
 (:name "kill whole middle line"
  :before "one\ntw▮o\nthree"
  :command kill-whole-line)
 (:name "kill whole last line with newline"
  :before "one\ntw▮o\n"
  :command kill-whole-line)
 (:name "kill whole last line without newline"
  :before "one\ntw▮o"
  :command kill-whole-line)
 (:name "join previous line in middle"
  :before "one\ntw▮o\nthree"
  :command (lambda () (interactive) (join-line -1)))
 (:name "join previous line at last line"
  :before "one\ntw▮o"
  :command (lambda () (interactive) (join-line -1)))
 (:name "join previous line strips leading whitespace"
  :before "one\ntw▮o\n   three"
  :command (lambda () (interactive) (join-line -1)))
 (:name "sort lines unsorted region"
  :before "zebra\n◆mango\napple▮\nlast"
  :command sort-lines)
 (:name "sort lines already sorted region"
  :before "zero\n◆apple\nbanana▮\nlast"
  :command sort-lines)
 (:name "sort lines duplicate region"
  :before "zero\n◆banana\napple\nbanana▮\nlast"
  :command sort-lines)
 (:name "sort lines region not at line boundaries"
  :before "zero\nal◆pha\nbet▮a\nlast"
  :command sort-lines))

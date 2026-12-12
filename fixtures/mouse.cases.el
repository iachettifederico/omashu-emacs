;;; Mouse oracle actions use xterm SGR bytes at 1-based terminal cells.
;;; Modifier bit 24 is C-M; this fixture maps it to the editor's H mouse binding.
((:name "click in text"
  :before "alpha\nbeta\ngamma\n"
  :actions ((:events ((0.0 "\e[<0;8;2M\e[<0;8;2m")) :snapshot "after-click")))
 (:name "click past end of line"
  :before "alpha\nb\ngamma\n"
  :actions ((:events ((0.0 "\e[<0;30;2M\e[<0;30;2m")) :snapshot "after-click")))
 (:name "click line number gutter"
  :before "alpha\nbeta\n"
  :setup ((display-line-numbers-mode 1))
  :actions ((:events ((0.0 "\e[<0;1;2M\e[<0;1;2m")) :snapshot "after-click")))
 (:name "click selects other window and moves its point"
  :before "left text\n"
  :setup ((split-window-right) (other-window 1) (switch-to-buffer (get-buffer-create "*mouse-other*")) (erase-buffer) (insert "right text\n") (goto-char (point-min)) (other-window -1))
  :actions ((:events ((0.0 "\e[<0;50;1M\e[<0;50;1m")) :snapshot "after-click")))
 (:name "drag within a line"
  :before "alpha beta\n"
  :actions ((:events ((0.0 "\e[<0;7;1M") (0.2 "\e[<32;11;1M") (0.2 "\e[<0;11;1m")) :snapshot "after-drag")))
 (:name "drag across lines"
  :before "alpha\nbeta\ngamma\n"
  :actions ((:events ((0.0 "\e[<0;4;1M") (0.2 "\e[<32;3;3M") (0.2 "\e[<0;3;3m")) :snapshot "after-drag")))
 (:name "drag past window bottom"
  :before "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\neleven\ntwelve\nthirteen\nfourteen\nfifteen\nsixteen\nseventeen\neighteen\nnineteen\ntwenty\ntwenty-one\ntwenty-two\ntwenty-three\ntwenty-four\ntwenty-five\n"
  :actions ((:events ((0.0 "\e[<0;2;20M") (0.2 "\e[<32;4;23M") (0.2 "\e[<32;4;24M") (0.2 "\e[<0;4;24m")) :snapshot "after-drag")))
 (:name "double click word"
  :before "hello world\n"
  :actions ((:events ((0.0 "\e[<0;2;1M\e[<0;2;1m\e[<0;2;1M\e[<0;2;1m")) :snapshot "after-double-click")))
 (:name "triple click line"
  :before "hello world\nsecond line\n"
  :actions ((:events ((0.0 "\e[<0;2;1M\e[<0;2;1m\e[<0;2;1M\e[<0;2;1m\e[<0;2;1M\e[<0;2;1m")) :snapshot "after-triple-click")))
 (:name "click deactivates region"
  :before "al◆pha▮\nbeta\n"
  :actions ((:events ((0.0 "\e[<0;7;2M\e[<0;7;2m")) :snapshot "after-click")))
 )

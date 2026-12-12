;;; Wheel oracle actions use xterm SGR wheel bytes at 1-based terminal cells.
;;; 64/65 are up/down; Shift adds 4 and Control adds 16.
((:name "wheel down one notch"
  :capture-window-state t
  :before "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\neleven\ntwelve\nthirteen\nfourteen\nfifteen\nsixteen\nseventeen\neighteen\nnineteen\ntwenty\ntwenty-one\ntwenty-two\ntwenty-three\ntwenty-four\ntwenty-five\ntwenty-six\ntwenty-seven\ntwenty-eight\n"
  :actions ((:events ((0.0 "\e[<65;8;12M")) :snapshot "down")))
 (:name "wheel progressive rapid down and up"
  :capture-window-state t
  :before "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\neleven\ntwelve\nthirteen\nfourteen\nfifteen\nsixteen\nseventeen\neighteen\nnineteen\ntwenty\ntwenty-one\ntwenty-two\ntwenty-three\ntwenty-four\ntwenty-five\ntwenty-six\ntwenty-seven\ntwenty-eight\nthirty\nthirty-one\nthirty-two\nthirty-three\nthirty-four\nthirty-five\nthirty-six\nthirty-seven\nthirty-eight\nthirty-nine\nforty\n"
  :actions ((:events ((0.0 "\e[<65;8;12M") (0.02 "\e[<65;8;12M") (0.02 "\e[<65;8;12M") (0.02 "\e[<65;8;12M")) :snapshot "rapid-down")
            (:events ((0.02 "\e[<64;8;12M") (0.02 "\e[<64;8;12M") (0.02 "\e[<64;8;12M") (0.02 "\e[<64;8;12M")) :snapshot "back-up")))
 (:name "wheel at buffer boundaries"
  :capture-window-state t
  :before "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\neleven\ntwelve\nthirteen\nfourteen\nfifteen\nsixteen\nseventeen\neighteen\nnineteen\ntwenty\ntwenty-one\ntwenty-two\ntwenty-three\ntwenty-four\ntwenty-five\ntwenty-six\ntwenty-seven\ntwenty-eight\n"
  :actions ((:events ((0.0 "\e[<64;8;12M")) :snapshot "at-start")
            (:events ((0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M") (0.05 "\e[<65;8;12M")) :snapshot "at-end")))
 (:name "wheel non-selected window"
  :before "left one\nleft two\nleft three\nleft four\nleft five\nleft six\nleft seven\nleft eight\nleft nine\nleft ten\nleft eleven\nleft twelve\nleft thirteen\nleft fourteen\nleft fifteen\nleft sixteen\nleft seventeen\nleft eighteen\nleft nineteen\nleft twenty\nleft twenty-one\nleft twenty-two\nleft twenty-three\nleft twenty-four\nleft twenty-five\n"
  :setup ((split-window-right) (other-window 1) (switch-to-buffer (get-buffer-create "*mouse-other*")) (erase-buffer) (insert "right one\nright two\nright three\nright four\nright five\nright six\nright seven\nright eight\nright nine\nright ten\nright eleven\nright twelve\nright thirteen\nright fourteen\nright fifteen\nright sixteen\nright seventeen\nright eighteen\nright nineteen\nright twenty\nright twenty-one\nright twenty-two\nright twenty-three\nright twenty-four\nright twenty-five\n") (goto-char (point-min)) (other-window -1))
  :capture-window-state t
  :actions ((:events ((0.0 "\e[<65;60;12M")) :snapshot "other-down")))
 (:name "shift wheel hscroll"
  :before "01234567890123456789012345678901234567890123456789012345678901234567890123456789\n"
  :capture-window-state t
  :actions ((:events ((0.0 "\e[<69;40;1M")) :snapshot "right") (:events ((0.1 "\e[<68;40;1M")) :snapshot "left")))
 (:name "control wheel text scale"
  :before "scale me\n"
  :capture-window-state t
  :actions ((:events ((0.0 "\e[<80;8;1M")) :snapshot "increase") (:events ((0.1 "\e[<81;8;1M")) :snapshot "decrease"))))

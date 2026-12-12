;;; Middle/right mouse oracle actions use xterm SGR button numbers: middle=1, right=2.
;;; Terminal Emacs has no PRIMARY selection provider, so mouse-yank-primary is
;;; covered by direct in-memory public-API tests; these record mouse-save-then-kill.
((:name "right click saves region to kill ring"
  :before "alpha▮\nbeta\ngamma\n"
  :capture-kill-ring t
  :actions ((:events ((0.0 "\e[<2;3;2M\e[<2;3;2m")) :snapshot "saved")))
 (:name "second right click at same position kills saved region"
  :before "alpha▮\nbeta\ngamma\n"
  :capture-kill-ring t
  :actions ((:events ((0.0 "\e[<2;4;2M\e[<2;4;2m")) :snapshot "saved")
            (:events ((1.0 "\e[<2;4;2M\e[<2;4;2m")) :snapshot "killed")))
 (:name "right click extends active region"
  :before "al◆pha▮\nbeta\ngamma\n"
  :capture-kill-ring t
  :actions ((:events ((0.0 "\e[<2;3;3M\e[<2;3;3m")) :snapshot "extended")))
 (:name "right click before point saves backward region"
  :before "alpha\nbeta▮\ngamma\n"
  :capture-kill-ring t
  :actions ((:events ((0.0 "\e[<2;3;1M\e[<2;3;1m")) :snapshot "saved-backward"))))

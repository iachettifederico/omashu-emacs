;;; Mouse target recordings use xterm SGR bytes at 1-based terminal cells.
;;; Dired setup and normalization are shared with dired.cases.el.
((:name "dired quick file click"
  :before ""
  :setup ((load (expand-file-name "dired-support.el" record-mouse--cases-directory))
          (dired-record-setup) (dired dired-record-root) (dired-record-goto-file))
  :normalize dired-record-normalize :capture-window-state t :capture-target t
  :actions ((:events ((0.0 "\e[<0;3;8M") (0.1 "\e[<0;3;8m")) :snapshot "file")))
 (:name "dired quick directory click"
  :before ""
  :setup ((load (expand-file-name "dired-support.el" record-mouse--cases-directory))
          (dired-record-setup) (dired dired-record-root) (dired-record-goto-directory))
  :normalize dired-record-normalize :capture-window-state t :capture-target t
  :actions ((:events ((0.0 "\e[<0;3;4M") (0.1 "\e[<0;3;4m")) :snapshot "directory")))
 (:name "dired header click"
  :before ""
  :setup ((load (expand-file-name "dired-support.el" record-mouse--cases-directory))
          (dired-record-setup) (dired dired-record-root))
  :normalize dired-record-normalize :capture-target t
  :actions ((:events ((0.0 "\e[<0;3;1M") (0.1 "\e[<0;3;1m")) :snapshot "header")))
 (:name "dired slow file click"
  :before ""
  :setup ((load (expand-file-name "dired-support.el" record-mouse--cases-directory))
          (dired-record-setup) (dired dired-record-root) (dired-record-goto-file))
  :normalize dired-record-normalize :capture-target t
  :actions ((:events ((0.0 "\e[<0;3;8M") (0.6 "\e[<0;3;8m")) :snapshot "slow")))
 (:name "mode line drag beyond minimum"
  :before "one\ntwo\nthree\n"
  :setup ((split-window-below))
  :capture-window-state t
  :actions ((:events ((0.0 "\e[<0;20;12M") (0.1 "\e[<32;20;22M") (0.1 "\e[<0;20;22m")) :snapshot "dragged")))
 (:name "vertical divider drag beyond minimum"
  :before "one\ntwo\nthree\n"
  :setup ((split-window-right))
  :capture-window-state t
  :actions ((:events ((0.0 "\e[<0;40;8M") (0.1 "\e[<32;75;8M") (0.1 "\e[<0;75;8m")) :snapshot "dragged"))))

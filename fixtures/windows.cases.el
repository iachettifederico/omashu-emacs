((:name "split below, select other, delete selected, and delete others"
  :capture-windows t
  :capture-errors t
  :setup ((delete-other-windows)
          (switch-to-buffer (get-buffer-create "windows-main"))
          (with-current-buffer "windows-main" (erase-buffer) (insert "main\n")))
  :start (recursive-edit)
  :actions ((:keys "C-x 2" :snapshot "after-c-x-2")
            (:keys "C-x o" :snapshot "after-c-x-o")
            (:keys "C-x 0" :snapshot "after-c-x-0")
            (:keys "C-x 1" :snapshot "after-c-x-1")
            (:keys "C-]")))
 (:name "split right then split below in right window"
  :capture-windows t
  :capture-errors t
  :setup ((delete-other-windows)
          (switch-to-buffer (get-buffer-create "windows-main")))
  :start (recursive-edit)
  :actions ((:keys "C-x 3" :snapshot "after-c-x-3")
            (:keys "C-x o")
            (:keys "C-x 2" :snapshot "after-nested-c-x-2")
            (:keys "C-]")))
 (:name "delete sole window reports an error"
  :capture-windows t
  :capture-errors t
  :setup ((delete-other-windows))
  :start (recursive-edit)
  :actions ((:keys "C-x 0" :snapshot "after-c-x-0")
            (:keys "C-]")))
 (:name "two windows keep independent point in the same buffer"
  :capture-windows t
  :capture-errors t
  :setup ((delete-other-windows)
          (switch-to-buffer (get-buffer-create "windows-points"))
          (erase-buffer)
          (insert "one\ntwo\nthree\nfour\n")
          (goto-char (point-min)))
  :start (recursive-edit)
  :actions ((:keys "C-x 2")
            (:command next-line)
            (:command next-line :snapshot "after-moving-top-window")
            (:keys "C-x o" :snapshot "after-selecting-bottom-window")
            (:command next-line :snapshot "after-moving-bottom-window")
            (:keys "C-]")))
 (:name "windmove in a two by two layout and at frame edges"
  :capture-windows t
  :capture-errors t
  :setup ((delete-other-windows)
          (switch-to-buffer (get-buffer-create "windows-main")))
  :start (recursive-edit)
  :actions ((:keys "C-x 3")
            (:keys "C-x o")
            (:keys "C-x 2")
            (:command windmove-left)
            (:keys "C-x 2" :snapshot "initial-grid")
            (:command windmove-right :snapshot "after-windmove-right")
            (:command windmove-down :snapshot "after-windmove-down")
            (:command windmove-left :snapshot "after-windmove-left")
            (:command windmove-up :snapshot "after-windmove-up")
            (:command windmove-up :snapshot "after-windmove-up-edge")
            (:keys "C-]")))
 (:name "balance windows equalizes uneven splits"
  :capture-windows t
  :capture-errors t
  :setup ((delete-other-windows)
          (switch-to-buffer (get-buffer-create "windows-main")))
  :start (recursive-edit)
  :actions ((:keys "C-x 2")
            (:keys "C-x 2" :snapshot "before-balance")
            (:command balance-windows :snapshot "after-balance")
            (:keys "C-]")))
 (:name "winner undo and redo restore layouts"
  :capture-windows t
  :capture-errors t
  :setup ((delete-other-windows)
          (winner-mode 1)
          (switch-to-buffer (get-buffer-create "windows-main")))
  :start (recursive-edit)
  :actions ((:keys "C-x 3" :snapshot "before-c-x-1")
            (:keys "C-x 1" :snapshot "after-c-x-1")
            (:keys "C-c <left>" :snapshot "after-winner-undo")
            (:keys "C-c <right>" :snapshot "after-winner-redo")
            (:keys "C-]")))
 (:name "winner undo with no history reports a message"
  :capture-windows t
  :capture-errors t
  :setup ((delete-other-windows)
          (winner-mode 1))
  :start (recursive-edit)
  :actions ((:keys "C-c <left>" :snapshot "after-winner-undo")
            (:keys "C-]")))
 (:name "other-window buffer commands split right from one window"
  :capture-windows t
  :capture-errors t
  :setup ((delete-other-windows)
          (setq split-height-threshold nil split-width-threshold 0)
          (switch-to-buffer (get-buffer-create "windows-main"))
          (get-buffer-create "windows-other"))
  :start (recursive-edit)
  :actions ((:keys "C-x 4 b windows-other RET" :snapshot "after-switch-to-buffer-other-window")
            (:keys "C-x 1")
            (:keys "C-x 4 f .cache/ivy-files/alpha.txt RET" :snapshot "after-find-file-other-window")
            (:keys "C-]")))
 (:name "other-window buffer commands reuse an existing split"
  :capture-windows t
  :capture-errors t
  :setup ((delete-other-windows)
          (setq split-height-threshold nil split-width-threshold 0)
          (switch-to-buffer (get-buffer-create "windows-main"))
          (get-buffer-create "windows-other"))
  :start (recursive-edit)
  :actions ((:keys "C-x 3" :snapshot "initial-split")
            (:keys "C-x 4 b windows-other RET" :snapshot "after-switch-to-buffer-other-window")
            (:keys "C-x o")
            (:keys "C-x 4 f .cache/ivy-files/alpha.txt RET" :snapshot "after-find-file-other-window")
            (:keys "C-]"))))

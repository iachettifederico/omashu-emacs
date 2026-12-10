((:name "self inserts amalgamate into one undo"
  :capture-buffer t
  :capture-errors t
  :requires (undo-tree)
  :setup ((switch-to-buffer (get-buffer-create "undo-record"))
          (erase-buffer)
          (fundamental-mode)
          (global-undo-tree-mode 1))
  :start (recursive-edit)
  :actions ((:keys "abc" :snapshot "after-insert")
            (:keys "C-/" :snapshot "after-undo")
            (:keys "C-]")))
 (:name "undo text newline text with command boundaries"
  :capture-buffer t
  :capture-errors t
  :requires (undo-tree)
  :setup ((switch-to-buffer (get-buffer-create "undo-record"))
          (erase-buffer)
          (fundamental-mode)
          (global-undo-tree-mode 1))
  :start (recursive-edit)
  :actions ((:keys "abc RET de" :snapshot "after-edits")
            (:keys "C-/" :snapshot "after-first-undo")
            (:keys "C-/" :snapshot "after-second-undo")
            (:keys "C-]")))
 (:name "undo then redo restores text"
  :capture-buffer t
  :capture-errors t
  :requires (undo-tree)
  :setup ((switch-to-buffer (get-buffer-create "undo-record"))
          (erase-buffer)
          (fundamental-mode)
          (global-undo-tree-mode 1))
  :start (recursive-edit)
  :actions ((:keys "abc" :snapshot "after-insert")
            (:keys "C-/" :snapshot "after-undo")
            (:keys "C-?" :snapshot "after-redo")
            (:keys "C-]")))
 (:name "undo then edit then redo preserves old branch"
  :capture-buffer t
  :capture-errors t
  :requires (undo-tree)
  :setup ((switch-to-buffer (get-buffer-create "undo-record"))
          (erase-buffer)
          (fundamental-mode)
          (global-undo-tree-mode 1))
  :start (recursive-edit)
  :actions ((:keys "abc" :snapshot "after-insert")
            (:keys "C-/" :snapshot "after-undo")
            (:keys "X" :snapshot "after-new-branch")
            (:keys "M-_" :snapshot "after-redo")
            (:keys "C-]")))
 (:name "undo at beginning of history messages"
  :capture-buffer t
  :capture-errors t
  :requires (undo-tree)
  :setup ((switch-to-buffer (get-buffer-create "undo-record"))
          (erase-buffer)
          (fundamental-mode)
          (global-undo-tree-mode 1))
  :start (recursive-edit)
  :actions ((:keys "a")
            (:keys "C-/")
            (:keys "C-/" :snapshot "after-undo-at-history-start")
            (:keys "C-]"))))

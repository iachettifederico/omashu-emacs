;; S9 terminal oracle.  The interactive recorder redraws after every injected key.
;; TTY continuation consumes its final column for `\\`; each `terminal_width` is
;; therefore one wider than the corresponding GUI text width.  The glyph is a
;; display continuation marker only and never appears in buffer snapshots.
((:name "word boundaries and visual goal column"
  :no-ivy t :recursive-edit t :capture-buffer t
  :setup ((setq-default truncate-lines nil) (setq-default word-wrap t)
          (setq-local truncate-lines nil) (setq-local word-wrap t)
          (setq-local tab-width 2) (setq line-move-visual t)
          (global-display-line-numbers-mode 1) (global-hl-line-mode 1)
          (set-frame-size (selected-frame) 21 24)
          (switch-to-buffer (get-buffer-create "*word-wrap*"))
          (erase-buffer) (insert "▮zero one two three four five six seven eight nine")
          (goto-char (point-min)) (search-forward "▮") (replace-match "") (goto-char (point-min)) (deactivate-mark))
  :snapshot-data (lambda ()
                   (let ((start (window-start)) (end (point-max)))
                     `((terminal_width . ,(frame-width))
                       (text_width . ,(window-body-width))
                       (point_screen_row . ,(count-screen-lines start (point) nil (selected-window)))
                       (position_screen_rows . ,(vconcat (mapcar (lambda (position) (save-excursion (goto-char position) `((position . ,(1- position)) (screen_row . ,(count-screen-lines start position nil (selected-window))) (column . ,(current-column))))) (number-sequence (point-min) end)))))))
  :start (recursive-edit)
  :actions ((:snapshot "initial") (:keys "C-n" :snapshot "next-1") (:keys "C-n" :snapshot "next-2") (:keys "C-p" :snapshot "previous" ) (:keys "C-]")))
 (:name "overlong word breaks at edge"
  :no-ivy t :recursive-edit t :capture-buffer t
  :setup ((setq-default truncate-lines nil) (setq-default word-wrap t)
          (setq-local truncate-lines nil) (setq-local word-wrap t)
          (setq-local tab-width 2) (setq line-move-visual t)
          (global-display-line-numbers-mode 1) (global-hl-line-mode 1)
          (set-frame-size (selected-frame) 13 24)
          (switch-to-buffer (get-buffer-create "*word-wrap*"))
          (erase-buffer) (insert "▮abcdefghijklmnopqrstuv") (goto-char (point-min)) (search-forward "▮") (replace-match "") (goto-char (point-min)) (deactivate-mark))
  :snapshot-data (lambda () `((terminal_width . ,(frame-width)) (text_width . ,(window-body-width)) (point_screen_row . ,(count-screen-lines (window-start) (point) nil (selected-window)))))
  :start (recursive-edit)
  :actions ((:snapshot "initial") (:keys "C-n" :snapshot "next") (:keys "C-p" :snapshot "previous") (:keys "C-]")))
 (:name "trailing spaces have display rows"
  :no-ivy t :recursive-edit t :capture-buffer t
  :setup ((setq-default truncate-lines nil) (setq-default word-wrap t)
          (setq-local truncate-lines nil) (setq-local word-wrap t)
          (setq-local tab-width 2) (setq line-move-visual t)
          (global-display-line-numbers-mode 1) (global-hl-line-mode 1)
          (set-frame-size (selected-frame) 13 24)
          (switch-to-buffer (get-buffer-create "*word-wrap*"))
          (erase-buffer) (insert "▮alpha beta    gamma") (goto-char (point-min)) (search-forward "▮") (replace-match "") (goto-char (point-min)) (deactivate-mark))
  :snapshot-data (lambda () `((terminal_width . ,(frame-width)) (text_width . ,(window-body-width)) (point_screen_row . ,(count-screen-lines (window-start) (point) nil (selected-window)))))
  :start (recursive-edit)
  :actions ((:snapshot "initial") (:keys "C-n" :snapshot "next") (:keys "C-]")))
 (:name "point at wrap boundary and logical line commands"
  :no-ivy t :recursive-edit t :capture-buffer t
  :setup ((setq-default truncate-lines nil) (setq-default word-wrap t)
          (setq-local truncate-lines nil) (setq-local word-wrap t)
          (setq-local tab-width 2) (setq line-move-visual t)
          (global-display-line-numbers-mode 1) (global-hl-line-mode 1)
          (set-frame-size (selected-frame) 13 24)
          (switch-to-buffer (get-buffer-create "*word-wrap*"))
          (erase-buffer) (insert "alpha beta ▮gamma delta")
          (goto-char (point-min)) (search-forward "▮") (replace-match "") (goto-char 12) (deactivate-mark))
  :snapshot-data (lambda () `((terminal_width . ,(frame-width)) (text_width . ,(window-body-width)) (point_screen_row . ,(count-screen-lines (window-start) (point) nil (selected-window)))))
  :start (recursive-edit)
  :actions ((:snapshot "boundary") (:keys "C-a" :snapshot "beginning") (:keys "C-e" :snapshot "end") (:keys "C-]")))
 (:name "literal tab uses two columns near edge"
  :no-ivy t :recursive-edit t :capture-buffer t
  :setup ((setq-default truncate-lines nil) (setq-default word-wrap t)
          (setq-local truncate-lines nil) (setq-local word-wrap t)
          (setq-local tab-width 2) (setq line-move-visual t)
          (global-display-line-numbers-mode 1) (global-hl-line-mode 1)
          (set-frame-size (selected-frame) 15 24)
          (switch-to-buffer (get-buffer-create "*word-wrap*"))
          (erase-buffer) (insert "▮alpha beta\tgamma delta") (goto-char (point-min)) (search-forward "▮") (replace-match "") (goto-char (point-min)) (deactivate-mark))
  :snapshot-data (lambda () `((terminal_width . ,(frame-width)) (text_width . ,(window-body-width)) (point_screen_row . ,(count-screen-lines (window-start) (point) nil (selected-window))) (column . ,(current-column))))
  :start (recursive-edit)
  :actions ((:snapshot "initial") (:keys "C-n" :snapshot "next") (:keys "C-p" :snapshot "previous") (:keys "C-]")))
 (:name "narrow right window wraps again"
  :no-ivy t :recursive-edit t :capture-buffer t
  :setup ((setq-default truncate-lines nil) (setq-default word-wrap t)
          (setq-local truncate-lines nil) (setq-local word-wrap t)
          (setq-local tab-width 2) (setq line-move-visual t)
          (global-display-line-numbers-mode 1) (global-hl-line-mode 1)
          (set-frame-size (selected-frame) 41 24)
          (switch-to-buffer (get-buffer-create "*word-wrap*"))
          (erase-buffer) (insert "▮alpha beta gamma delta epsilon zeta eta theta") (goto-char (point-min)) (search-forward "▮") (replace-match "") (goto-char (point-min)) (deactivate-mark))
  :snapshot-data (lambda () `((terminal_width . ,(frame-width)) (text_width . ,(window-body-width)) (point_screen_row . ,(count-screen-lines (window-start) (point) nil (selected-window)))))
  :start (recursive-edit)
  :actions ((:snapshot "wide") (:keys "C-x 3" :snapshot "narrow-right") (:keys "C-n" :snapshot "next") (:keys "C-]"))))

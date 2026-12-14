;; Real command-loop recordings for Magit M11 S1/S8.  Every case uses a new
;; repository under its recorder run directory; magit-support normalizes it.
((:name "status layout level two"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "layout" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-section t :capture-windows t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :start (magit-record-open) :actions ((:snapshot "opened")))
 (:name "full frame status and quit restores split"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "quit" t) (magit-record-split-window))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :start (magit-record-open) :actions ((:snapshot "full-frame") (:keys "q") (:command magit-record-dismiss-warnings :snapshot "restored")))
 (:name "next and previous status sections"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "navigation" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-section t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :start (magit-record-open) :actions ((:snapshot "open") (:keys "n" :snapshot "next") (:keys "p" :snapshot "previous")))
 (:name "tab folds file and section"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "folding" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-section t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :start (magit-record-open) :actions ((:command magit-record-goto-file :snapshot "file") (:keys "TAB" :snapshot "file-folded") (:command magit-record-goto-unstaged :snapshot "unstaged") (:keys "TAB" :snapshot "section-folded")))
 (:name "stage and unstage file"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "stage-file" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-section t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :start (magit-record-open) :actions ((:command magit-record-goto-file) (:keys "s" :wait 1 :snapshot "staged") (:command magit-record-goto-staged-file) (:keys "u" :wait 1 :snapshot "unstaged")))
 (:name "stage and unstage hunk"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "stage-hunk" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-section t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :start (magit-record-open) :actions ((:command magit-record-goto-hunk :snapshot "hunk") (:keys "s" :wait 1 :snapshot "staged") (:command magit-record-goto-staged-hunk) (:keys "u" :wait 1 :snapshot "unstaged")))
 (:name "discard unstaged file confirmation"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "discard-file" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-section t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :start (magit-record-open) :actions ((:command magit-record-goto-file) (:keys "k" :snapshot "confirm") (:keys "y" :wait 1 :snapshot "discarded")))
 (:name "return visits file"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "visit-file" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-section t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :start (magit-record-open) :actions ((:command magit-record-goto-file) (:keys "RET" :snapshot "visited")))
 (:name "return visits hunk line"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "visit-hunk" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-section t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :start (magit-record-open) :actions ((:command magit-record-goto-hunk) (:keys "RET" :snapshot "visited")))
 (:name "refresh shows external change"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "refresh" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-section t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :start (magit-record-open) :actions ((:command magit-record-external-change) (:keys "g" :wait 1 :snapshot "refreshed")))
 (:name "commit message completes"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "commit" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-section t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :start (magit-record-open) :actions ((:keys "c c" :wait 1 :snapshot "message-buffer") (:keys "recorded SPC commit" :snapshot "typed") (:keys "C-c C-c" :wait 1 :snapshot "committed")))
 (:name "commit message aborts"
  :diverge "recording artifact: in the emacs -nw recorder C-c C-k still commits; the user confirmed their Emacs cancels (magit-m11 L3)"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "abort" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-section t :snapshot-data magit-record-snapshot-data
  :recursive-edit t :end-delay 1 :start (magit-record-open) :actions ((:keys "c c" :wait 1 :snapshot "message-buffer") (:keys "aborted SPC commit" :snapshot "typed") (:keys "C-c C-k") (:command magit-record-wait-for-git :snapshot "aborted"))))

;; Real command-loop recordings for Magit M11 S5/S8/S11 rebase, revert, and ignore.
;; Ivy is enabled by the shared recorder for every completing prompt.
((:name "rebase onto upstream"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-rebase "rebase-upstream"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-rebase-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "r u" :wait 1 :snapshot "rebased-onto-upstream")))
 (:name "rebase onto push remote"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-rebase "rebase-push-remote" nil t))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-rebase-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "r p" :wait 1 :snapshot "rebased-onto-push-remote")))
 (:name "rebase onto selected branch"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-rebase "rebase-elsewhere"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-rebase-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "r e" :snapshot "rebase-onto-prompt")
            (:keys "origin/main RET" :wait 1 :snapshot "rebased-onto-selected-branch")))
 (:name "conflicting rebase abort"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-rebase "rebase-conflict-abort" t))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-rebase-transient-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "r u" :wait 1 :snapshot "rebase-stopped")
            (:keys "r" :snapshot "rebase-actions-popup")
            (:keys "a y" :wait 1 :snapshot "aborted")))
 (:name "conflicting rebase skip"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-rebase "rebase-conflict-skip" t))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-rebase-transient-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "r u" :wait 1 :snapshot "rebase-stopped")
            (:keys "r s" :wait 1 :snapshot "skipped")))
 (:name "conflicting rebase resolve and continue"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-rebase "rebase-conflict-continue" t))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-rebase-transient-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "r u" :wait 1 :snapshot "rebase-stopped")
            (:command magit-record-resolve-conflict)
            (:command magit-record-goto-conflict)
            (:keys "s" :wait 1 :snapshot "resolved-and-staged")
            (:keys "r r" :wait 1 :snapshot "continue-message")
            (:keys "C-c C-c" :wait 1 :snapshot "continued")))
 (:name "interactive rebase edit todo"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-interactive-rebase "rebase-interactive"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-rebase-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "r i" :wait 1 :snapshot "select-commits")
            (:command magit-record-goto-rebase-one)
            (:keys "C-c C-c" :wait 1 :snapshot "todo")
            (:keys "M-n" :snapshot "moved-down")
            (:keys "s" :snapshot "squash")
            (:keys "n k" :snapshot "drop")
            (:keys "C-c C-c" :wait 1 :snapshot "squash-message")
            (:keys "C-c C-c" :wait 1 :snapshot "rebased")))
 (:name "interactive rebase cancel todo"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-interactive-rebase "rebase-interactive-cancel"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-rebase-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "r i" :wait 1 :snapshot "select-commits")
            (:command magit-record-goto-rebase-one)
            (:keys "C-c C-c" :wait 1 :snapshot "todo")
            (:keys "C-c C-k y" :wait 1 :snapshot "cancelled")))
 (:name "revert selected log commit"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-revert "revert-commit"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-rebase-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "l l" :wait 1 :snapshot "log")
            (:wait 2)
            (:command magit-record-goto-revert-commit)
            (:keys "V V" :snapshot "revert-prompt")
            (:keys "RET" :wait 1 :snapshot "revert-message")
            (:keys "C-c C-c" :wait 1 :snapshot "reverted")))
 (:name "revert unstaged hunk"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-revert "revert-hunk"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-rebase-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:command magit-record-goto-revert-hunk :snapshot "hunk")
            (:keys "V v" :wait 1 :snapshot "revert-prompt")
            (:keys "RET" :wait 1 :snapshot "reverted")))
 (:name "ignore file locally"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-ignore "ignore-local"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-ignore-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:command magit-record-goto-untracked)
            (:keys "i p" :snapshot "ignore-prompt")
            (:keys "RET" :wait 1 :snapshot "ignored")))
 (:name "ignore file in gitignore"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-ignore "ignore-toplevel"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-ignore-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:command magit-record-goto-untracked)
            (:keys "i t" :snapshot "ignore-prompt")
            (:keys "RET" :wait 1 :snapshot "ignored"))))

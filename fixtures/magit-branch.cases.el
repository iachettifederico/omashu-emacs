;; Real command-loop recordings for Magit M11 S4 branch and stash commands.
;; The Magit recorder shell exposes only the Magit package cache, not ivy, so these
;; use completing-read without Ivy (as the existing Magit fixtures do).
((:name "checkout feature branch"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-branch "branch-checkout"))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-buffer-face-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "b b" :snapshot "checkout-prompt")
            (:keys "feature RET" :wait 1 :snapshot "checked-out")))
 (:name "create topic branch"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-branch "branch-create"))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-buffer-face-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "b c" :snapshot "start-prompt")
            (:keys "RET" :snapshot "name-prompt")
            (:keys "topic RET" :wait 1 :snapshot "created")))
 (:name "stash and pop work in progress"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-branch "branch-stash"))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-buffer-face-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "z z" :snapshot "stash-prompt")
            (:keys "wip RET" :wait 1 :snapshot "stashed")
            (:keys "z p" :snapshot "pop-prompt")
            (:keys "RET" :wait 1 :snapshot "popped"))))

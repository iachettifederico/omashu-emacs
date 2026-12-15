;; Real command-loop recordings for Magit M11 S4, S10, and S11 branch and stash commands.
;; Ivy is enabled by the shared recorder for all prompts below.
((:name "checkout feature branch"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-branch "branch-checkout"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-buffer-face-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "b b" :snapshot "checkout-prompt")
            (:keys "feature RET" :wait 1 :snapshot "checked-out")))
 (:name "create topic branch"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-branch "branch-create"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-buffer-face-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "b c" :snapshot "start-prompt")
            (:keys "RET" :snapshot "name-prompt")
            (:keys "topic RET" :wait 1 :snapshot "created")))
 (:name "stash and pop work in progress"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-branch "branch-stash"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-buffer-face-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "z z" :snapshot "stash-prompt")
            (:keys "wip RET" :wait 1 :snapshot "stashed")
            (:keys "z p" :snapshot "pop-prompt")
            (:keys "RET" :wait 1 :snapshot "popped")))
 (:name "spin off unpushed commits"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-spin "branch-spin-off" t))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-spin-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "b s" :snapshot "spin-off-name-prompt")
            (:keys "spun RET" :wait 1 :snapshot "spun-off")))
 (:name "spin out unpushed commits"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-spin "branch-spin-out" t))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-spin-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "b S" :snapshot "spin-out-name-prompt")
            (:keys "spun RET" :wait 1 :snapshot "spun-out")))
 (:name "spin off with nothing unpushed"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-spin "branch-spin-off-clean"))
  :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-spin-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "b s" :snapshot "spin-off-clean-name-prompt")
            (:keys "spun RET" :wait 1 :snapshot "spin-off-clean"))))

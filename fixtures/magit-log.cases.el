;; Real command-loop recordings for Magit M11 S3 log, revision, and diff buffers.
((:name "log opens revision and returns to status"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-log "log-history"))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-buffer-face-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "l l" :snapshot "log")
            (:keys "n n RET" :snapshot "revision")
            (:keys "q" :snapshot "log-restored")
            (:keys "q" :snapshot "status-restored")))
 (:name "log graph shows every ref"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-graph-log "graph-log"))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-buffer-face-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "l l" :snapshot "graph-log")))
 (:name "diff shows unstaged changes"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-log "diff-unstaged"))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-buffer-face-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "d d" :snapshot "unstaged-diff"))))

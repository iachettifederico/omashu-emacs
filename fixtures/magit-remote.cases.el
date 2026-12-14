;; Real command-loop recordings for Magit M11 push, pull, and fetch.
((:name "push popup and upstream push"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-transient "remote-push" "magit-remote" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-remote-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "P" :snapshot "popup") (:keys "C-g" :snapshot "closed") (:keys "P u" :snapshot "running") (:wait 1 :snapshot "finished")))
 (:name "pull popup and upstream pull"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-transient "remote-pull" "magit-remote" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-remote-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "F" :snapshot "popup") (:keys "C-g" :snapshot "closed") (:keys "F u" :snapshot "running") (:wait 1 :snapshot "finished")))
 (:name "fetch popup and upstream fetch"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-transient "remote-fetch" "magit-remote" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-remote-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "f" :snapshot "popup") (:keys "C-g" :snapshot "closed") (:keys "f u" :snapshot "running") (:wait 1 :snapshot "finished")))
 (:name "push rejected non-fast-forward"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-rejected-push "remote-rejected" "magit-remote"))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-remote-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "P u" :snapshot "running") (:wait 1 :snapshot "failed")))
 (:name "remote configured without upstream"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-no-upstream "remote-no-upstream" "magit-remote"))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-remote-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "P" :snapshot "push-popup") (:keys "C-g" :snapshot "push-closed")
            (:keys "F" :snapshot "pull-popup") (:keys "C-g" :snapshot "pull-closed")
            (:keys "f" :snapshot "fetch-popup") (:keys "C-g" :snapshot "status")))
 (:name "configured push remote popups"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-push-default "remote-push-default" "magit-remote"))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-remote-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "P" :snapshot "popup") (:keys "C-g" :snapshot "push-closed")
            (:keys "F" :snapshot "pull-popup") (:keys "C-g" :snapshot "pull-closed")
            (:keys "f" :snapshot "fetch-popup") (:keys "C-g" :snapshot "status"))))

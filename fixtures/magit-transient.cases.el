;; Real command-loop recordings for Magit M11 S6 transient menus.
;; Each snapshot carries a category so replay tests can select popup or commit data.
((:name "commit transient closes with C-g"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-transient "transient-commit" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "c" :snapshot "popup") (:keys "C-g" :snapshot "closed")))
 (:name "commit transient all argument toggles"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-transient "transient-commit-all" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data
  :recursive-edit t :start (magit-record-open)
  ;; Execute the two-event -a infix as one command, without recorder markers in it.
  :actions ((:keys "c" :snapshot "popup") (:command magit-record-toggle-commit-all) (:snapshot "all-active") (:keys "C-g" :snapshot "closed")))
 (:name "commit editor template and summary limit"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare-transient "transient-commit-editor" "magit-commit-editor" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-commit-summary-snapshot-data
  :recursive-edit t :end-delay 1 :start (magit-record-open)
  :actions ((:keys "c c" :wait 1 :snapshot "template")
            (:keys "a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a a" :snapshot "long-summary")
            (:keys "C-c C-k" :wait 1 :snapshot "cancelled")))
 (:name "push transient closes with C-g"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file))) (magit-record-prepare-transient "transient-push" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data :recursive-edit t :start (magit-record-open) :actions ((:keys "P" :snapshot "popup") (:keys "C-g" :snapshot "closed")))
 (:name "pull transient closes with C-g"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file))) (magit-record-prepare-transient "transient-pull" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data :recursive-edit t :start (magit-record-open) :actions ((:keys "F" :snapshot "popup") (:keys "C-g" :snapshot "closed")))
 (:name "fetch transient closes with C-g"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file))) (magit-record-prepare-transient "transient-fetch" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data :recursive-edit t :start (magit-record-open) :actions ((:keys "f" :snapshot "popup") (:keys "C-g" :snapshot "closed")))
 (:name "log transient closes with C-g"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file))) (magit-record-prepare-transient "transient-log" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data :recursive-edit t :start (magit-record-open) :actions ((:keys "l" :snapshot "popup") (:keys "C-g" :snapshot "closed")))
 (:name "diff transient closes with C-g"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file))) (magit-record-prepare-transient "transient-diff" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data :recursive-edit t :start (magit-record-open) :actions ((:keys "d" :snapshot "popup") (:keys "C-g" :snapshot "closed")))
 (:name "branch transient closes with C-g"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file))) (magit-record-prepare-transient "transient-branch" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data :recursive-edit t :start (magit-record-open) :actions ((:keys "b" :snapshot "popup") (:keys "C-g" :snapshot "closed")))
 (:name "stash transient closes with C-g"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file))) (magit-record-prepare-transient "transient-stash" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data :recursive-edit t :start (magit-record-open) :actions ((:keys "z" :snapshot "popup") (:keys "C-g" :snapshot "closed")))
 (:name "rebase transient closes with C-g"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file))) (magit-record-prepare-transient "transient-rebase" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data :recursive-edit t :start (magit-record-open) :actions ((:keys "r" :snapshot "popup") (:keys "C-g" :snapshot "closed")))
 (:name "revert transient closes with C-g"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file))) (magit-record-prepare-transient "transient-revert" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data :recursive-edit t :start (magit-record-open) :actions ((:keys "V" :snapshot "popup") (:keys "C-g" :snapshot "closed")))
 (:name "ignore transient closes with C-g"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file))) (magit-record-prepare-transient "transient-ignore" "magit-transient-popup" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t :snapshot-data magit-record-transient-snapshot-data :recursive-edit t :start (magit-record-open) :actions ((:keys "i" :snapshot "popup") (:keys "C-g" :snapshot "closed"))))

;; Real command-loop recordings for Magit M11 S9 beginning/end of buffer.
;; C-< and C-> are installed by magit-record-configure, which represents the
;; requested global bindings layered on the user's recording configuration.
((:name "plain buffer C-> then C-<"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-configure))
  :no-ivy t :normalize magit-record-normalize :capture-buffer t :capture-selected t :capture-windows t :capture-section t
  :snapshot-data magit-record-buffer-ends-snapshot-data
  :recursive-edit t
  :start (progn
           (switch-to-buffer (get-buffer-create " *buffer-ends-plain*"))
           (erase-buffer)
           (insert "first line\nsecond line\nthird line\nfourth line\n")
           (goto-char (point-min))
           (forward-line 2)
           (move-to-column 3)
           (setq capture-interactive--target-buffer (current-buffer))
           (recursive-edit))
  :actions ((:snapshot "before")
            (:keys "C->" :snapshot "C-> end")
            (:keys "C-<" :snapshot "C-< beginning")))
 (:name "dired C-> then C-< follows remaps"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file)))
          (dired-record-setup)
          (load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-configure))
  :normalize dired-record-normalize :visible-text t :no-ivy t :capture-buffer t :capture-selected t :capture-windows t :capture-section t
  :snapshot-data magit-record-buffer-ends-snapshot-data
  :recursive-edit t :start (dired-record-open t)
  :actions ((:snapshot "before")
            (:keys "C->" :snapshot "C-> dired bottom")
            (:keys "C-<" :snapshot "C-< dired top")))
 (:name "magit status C and M buffer ends"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "buffer-ends-status" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t
  :snapshot-data magit-record-buffer-ends-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:snapshot "before")
            (:keys "C->" :snapshot "C-> status end")
            (:keys "C-<" :snapshot "C-< status beginning")
            (:keys "M->" :snapshot "M-> status end")
            (:keys "M-<" :snapshot "M-< status beginning")))
 (:name "magit log C-> then C-<"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "buffer-ends-log" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t
  :snapshot-data magit-record-buffer-ends-snapshot-data
  :recursive-edit t :start (magit-record-open)
  :actions ((:keys "l l" :snapshot "log opened")
            (:snapshot "before")
            (:keys "C->" :snapshot "C-> log end")
            (:keys "C-<" :snapshot "C-< log beginning")))
 (:name "magit diff C-> then C-<"
  :setup ((load (expand-file-name "magit-support.el" (file-name-directory capture-interactive--cases-file)))
          (magit-record-prepare "buffer-ends-diff" t))
  :no-ivy t :normalize magit-record-normalize :visible-text t :capture-buffer t :capture-selected t :capture-windows t :capture-section t
  :snapshot-data magit-record-buffer-ends-snapshot-data
  :recursive-edit t
  :start (progn
           (let ((default-directory magit-record-repo))
             (magit-status magit-record-repo))
           (setq capture-interactive--target-buffer (current-buffer))
           (magit-record-goto-file)
           (recursive-edit))
  :actions ((:keys "d d" :snapshot "diff opened")
            (:snapshot "before")
            (:keys "C->" :snapshot "C-> diff end")
            (:keys "C-<" :snapshot "C-< diff beginning"))))

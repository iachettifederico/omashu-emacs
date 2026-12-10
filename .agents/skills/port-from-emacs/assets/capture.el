;;; capture.el --- Record what real Emacs does for a set of cases -*- lexical-binding: t; -*-

;; Usage:
;;   emacs --batch -Q -l capture.el CASES.el OUT.json
;;
;; CASES.el holds one list of plists. Keys:
;;   :name     string, unique within the file (required)
;;   :before   buffer text; "▮" marks point, "◆" marks mark (activates the region)
;;   :mode     major-mode function to call (default: fundamental-mode)
;;   :requires packages to `require' from ~/.emacs.d/elpa (default: none)
;;   :defuns   function names to load from ~/.emacs.d/Readme.el (default: none)
;;   :setup    list of forms evaluated in the buffer before the action
;;   :command  command symbol run with `call-interactively'
;;   :keys     one key sequence (a `kbd' string) bound to a single command;
;;             used when :command is absent. Undefined keys become an error.
;;
;; OUT.json gets one object per case:
;;   name, before, after (text with ▮ and ◆ markers), kill (top of kill
;;   ring or null), messages (list), error (string or null).

(require 'json)
(require 'cl-lib)

(defconst port-capture-point-marker "▮")
(defconst port-capture-mark-marker "◆")
(defconst port-capture-config (expand-file-name "~/.emacs.d/Readme.el"))

(defvar port-capture--messages nil)

(defun port-capture--record-message (fmt &rest args)
  (when fmt
    (let ((text (apply #'format-message fmt args)))
      (unless (string-empty-p text)
        (push text port-capture--messages)))))

(defun port-capture--load-defuns (names)
  "Evaluate the top-level `defun' forms in the config whose names are in NAMES."
  (let ((missing (copy-sequence names)))
    (with-temp-buffer
      (insert-file-contents port-capture-config)
      (goto-char (point-min))
      (condition-case nil
          (while t
            (let ((form (read (current-buffer))))
              (when (and (eq (car-safe form) 'defun) (memq (cadr form) names))
                (eval form t)
                (setq missing (delq (cadr form) missing)))))
        (end-of-file nil)))
    (when missing
      (error "Defuns not found in %s: %S" port-capture-config missing))))

(defun port-capture--insert-with-markers (text)
  "Insert TEXT, put point at the point marker and mark at the mark marker."
  (insert text)
  (let (pt mk)
    (goto-char (point-min))
    (when (search-forward port-capture-mark-marker nil t)
      (replace-match "")
      (setq mk (point)))
    (goto-char (point-min))
    (when (search-forward port-capture-point-marker nil t)
      (replace-match "")
      (setq pt (point)))
    ;; Removing the point marker shifts a mark that comes after it.
    (when (and mk pt (> mk pt)) (setq mk (1- mk)))
    (goto-char (or pt (point-min)))
    (when mk
      (set-mark mk)
      (activate-mark))))

(defun port-capture--render ()
  "Return buffer text with point and (active) mark markers inserted."
  (let ((text (buffer-string))
        (pt (1- (point)))
        (mk (and (region-active-p) (1- (mark)))))
    (cond
     ((null mk)
      (concat (substring text 0 pt) port-capture-point-marker (substring text pt)))
     ((< mk pt)
      (concat (substring text 0 mk) port-capture-mark-marker
              (substring text mk pt) port-capture-point-marker (substring text pt)))
     (t
      (concat (substring text 0 pt) port-capture-point-marker
              (substring text pt mk) port-capture-mark-marker (substring text mk))))))

(defun port-capture--run-case (case)
  (let ((port-capture--messages nil)
        (kill-ring nil)
        (err nil)
        after)
    (with-temp-buffer
      ;; Commands like `delete-selection-mode' rely on transient-mark-mode.
      (transient-mark-mode 1)
      (funcall (or (plist-get case :mode) #'fundamental-mode))
      (port-capture--insert-with-markers (or (plist-get case :before) ""))
      (advice-add 'message :before #'port-capture--record-message)
      ;; Commands request deactivation by setting `deactivate-mark'; the command loop
      ;; does the actual deactivation after the command returns. Batch mode has no
      ;; command loop, so do that step ourselves (see the `unwind-protect' below).
      (setq deactivate-mark nil)
      (unwind-protect
          (condition-case e
              (progn
                (dolist (form (plist-get case :setup)) (eval form t))
                (setq deactivate-mark nil)
                (cond
                 ((plist-get case :command)
                  (let ((this-command (plist-get case :command)))
                    (call-interactively (plist-get case :command))))
                 ((plist-get case :keys)
                  ;; Look up the binding and call it directly: in batch mode
                  ;; `execute-kbd-macro' repeats the last command.
                  (let* ((keys (vconcat (kbd (plist-get case :keys))))
                         (binding (key-binding keys)))
                    (unless (commandp binding)
                      (error "Key sequence %s is undefined" (plist-get case :keys)))
                    (let ((last-command-event (aref keys (1- (length keys))))
                          (this-command binding))
                      (call-interactively binding nil keys))))
                 (t (error "Case has neither :command nor :keys"))))
            (error (setq err (error-message-string e))))
        (advice-remove 'message #'port-capture--record-message))
      (when deactivate-mark (deactivate-mark))
      (setq after (port-capture--render)))
    `((name . ,(plist-get case :name))
      (before . ,(or (plist-get case :before) ""))
      (after . ,after)
      (kill . ,(car kill-ring))
      (messages . ,(vconcat (nreverse port-capture--messages)))
      (error . ,err))))

(defun port-capture-main (cases-file out-file)
  (let* ((cases (with-temp-buffer
                  (insert-file-contents cases-file)
                  (read (current-buffer))))
         (requires (delete-dups (cl-mapcan (lambda (c) (copy-sequence (plist-get c :requires))) cases)))
         (defuns (delete-dups (cl-mapcan (lambda (c) (copy-sequence (plist-get c :defuns))) cases))))
    (when requires
      (setq package-user-dir (expand-file-name "~/.emacs.d/elpa"))
      (package-initialize)
      (mapc #'require requires))
    (when defuns (port-capture--load-defuns defuns))
    (let ((results (vconcat (mapcar #'port-capture--run-case cases)))
          (json-encoding-pretty-print t))
      (with-temp-file out-file
        (insert (json-encode results) "\n"))
      (message "port-capture: wrote %d case(s) to %s" (length results) out-file))))

(when noninteractive
  (let ((args command-line-args-left))
    (when (= (length args) 2)
      (setq command-line-args-left nil)
      (port-capture-main (expand-file-name (nth 0 args))
                         (expand-file-name (nth 1 args))))))

;;; capture.el ends here

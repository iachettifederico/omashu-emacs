;;; record-org-m16-core.el --- Record the M16 Org core oracle -*- lexical-binding: t; -*-

(require 'cl-lib)
(require 'json)
(require 'org)
(require 'kmacro)

(defvar org-m16--messages nil)

(defun org-m16--message (format-string &rest args)
  (when format-string
    (push (apply #'format-message format-string args) org-m16--messages)))

(defun org-m16--plain (text)
  (substring-no-properties text))

(defun org-m16--value (value)
  (cond ((null value) nil) ((stringp value) value) (t (prin1-to-string value))))

(defun org-m16--face-attributes (face)
  ;; Org can use named faces, face lists, and anonymous face property plists.
  ;; Preserve the raw spec and resolve every named face in it.
  (let ((faces (if (listp face) face (list face))))
    `((spec . ,(org-m16--value face))
      (resolved . ,(vconcat
                    (mapcar (lambda (item)
                              (let ((attributes (face-all-attributes item nil)))
                                `((face . ,(symbol-name item))
                                  (foreground . ,(org-m16--value (face-attribute item :foreground nil t)))
                                  (background . ,(org-m16--value (face-attribute item :background nil t)))
                                  (weight . ,(org-m16--value (face-attribute item :weight nil t)))
                                  (slant . ,(org-m16--value (face-attribute item :slant nil t)))
                                  (underline . ,(org-m16--value (face-attribute item :underline nil t)))
                                  (strike . ,(org-m16--value (face-attribute item :strike-through nil t)))
                                  (extend . ,(org-m16--value (face-attribute item :extend nil t)))
                                  (height . ,(org-m16--value (face-attribute item :height nil t)))
                                  (attributes . ,(vconcat
                                                  (mapcar (lambda (attribute)
                                                            `((name . ,(symbol-name (car attribute)))
                                                              (value . ,(org-m16--value (cdr attribute)))))
                                                          attributes))))))
                            (cl-remove-if-not #'facep faces)))))))

(defun org-m16--render-runs ()
  (let ((start (point-min)) result)
    (while (< start (point-max))
      (let* ((next (point-max)) (properties (text-properties-at start)))
        (dolist (property '(display face font-lock-face composition invisible))
          (setq next (min next (next-single-property-change start property nil (point-max)))))
        ;; Preserve boundaries for all text properties, not merely display ones.
        (let ((probe (1+ start)))
          (while (and (< probe next) (equal properties (text-properties-at probe)))
            (setq probe (1+ probe)))
          (setq next (min next probe)))
        (push `((start . ,start) (end . ,next) (text . ,(buffer-substring-no-properties start next))
                (face . ,(org-m16--value (get-text-property start 'face)))
                (font_lock_face . ,(org-m16--value (get-text-property start 'font-lock-face)))
                (face_attributes . ,(org-m16--face-attributes (get-text-property start 'face)))
                (font_lock_face_attributes . ,(org-m16--face-attributes (get-text-property start 'font-lock-face)))
                (display . ,(org-m16--value (get-text-property start 'display)))
                (invisible . ,(org-m16--value (get-text-property start 'invisible)))
                (properties . ,(vconcat (cl-loop for (name value) on properties by #'cddr
                                                 collect `((name . ,(symbol-name name))
                                                           (value . ,(org-m16--value value))))))) result)
        (setq start next)))
    (vconcat (nreverse result))))

(defun org-m16--props-at (needle)
  (goto-char (point-min))
  (search-forward needle)
  (let ((start (match-beginning 0)) (end (match-end 0)) result)
    (dolist (pos (number-sequence start (1- end)))
      (push `((offset . ,(- pos start))
              (character . ,(string (char-after pos)))
              (invisible . ,(format "%S" (get-text-property pos 'invisible)))
              (display . ,(format "%S" (get-text-property pos 'display)))
              (face . ,(org-m16--value (get-text-property pos 'face)))
              (font_lock_face . ,(org-m16--value (get-text-property pos 'font-lock-face)))) result))
    (nreverse result)))

(defun org-m16--visible ()
  (let ((result "") (pos (point-min)))
    (while (< pos (point-max))
      (unless (invisible-p pos)
        (setq result (concat result (string (char-after pos)))))
      (setq pos (1+ pos)))
    result))

(defun org-m16--call (fn)
  (let ((org-m16--messages nil))
    (advice-add 'message :before #'org-m16--message)
    (unwind-protect
        (progn (funcall fn) (nreverse org-m16--messages))
      (advice-remove 'message #'org-m16--message))))

(defun org-m16--faces ()
  (with-temp-buffer
    (insert "#+TITLE: Corpus title\n#+AUTHOR: Oracle\n# keyword comment\n* TODO [#A] Top :work:tag:\n** DONE [#B] Second :done:\n*** TODO Third\n**** Fourth\n\n*bold* /italic/ _underline_ =verbatim= ~code~ +strike+\n[[https://example.test/path][descriptive link]] and https://example.test/bare\n- plain item\n  1. ordered item\n  - [ ] checkbox\n\n#+begin_src ruby\nputs :ruby\n#+end_src\n#+begin_src emacs-lisp\n(message \"elisp\")\n#+end_src\n#+begin_src sh\necho shell\n#+end_src\n#+begin_quote\nquoted text\n#+end_quote\n#+begin_example\nexample text\n#+end_example\n\n| head | value |\n|------+-------|\n| cell | 1     |\n")
    (org-mode)
    (font-lock-mode 1)
    (setq-local org-src-fontify-natively t)
    (font-lock-flush)
    (font-lock-ensure)
    ;; Batch has no redisplay cycle to drive jit-lock; force that same region now.
    (font-lock-fontify-region (point-min) (point-max))
    `((corpus . ,(buffer-string))
      (font-lock . ((runs . ,(org-m16--render-runs))))
      (link_markup_properties . ,(org-m16--props-at "[[https://example.test/path][descriptive link]]")))))

(defun org-m16--cycle-record (command)
  `((messages . ,(org-m16--call command)) (visible . ,(org-m16--visible))))

(defun org-m16--folding ()
  (with-temp-buffer
    (insert "* One\n** Two\n*** Three\nbody\n** Four\nbody four\n* Five\nbody five\n\n- item\n| x | y |\n|---+---|\n| 1 | 2 |\nplain\n")
    (org-mode)
    (font-lock-flush)
    (font-lock-ensure)
    (goto-char (point-min))
    (let ((tab (mapcar (lambda (_) (org-m16--cycle-record #'org-cycle)) '(1 2 3 4)))
          shift-tab non-heading list-item table)
      (goto-char (point-min))
      (setq shift-tab (mapcar (lambda (_) (org-m16--cycle-record #'org-global-cycle)) '(1 2 3)))
      (goto-char (point-min)) (forward-line 9)
      (setq non-heading (org-m16--cycle-record #'org-cycle))
      (goto-char (point-min)) (forward-line 8)
      (setq list-item (org-m16--cycle-record #'org-cycle))
      (goto-char (point-min)) (forward-line 9)
      (setq table (org-m16--cycle-record #'org-cycle))
      `((tab . ,tab) (shift_tab . ,shift-tab) (non_heading_tab . ,non-heading)
        (list_item_tab . ,list-item) (table_tab . ,table)))))

(defun org-m16--startup ()
  (let ((file (make-temp-file "org-m16-startup-" nil ".org" "* Top\n** Child\nbody\n")))
    (unwind-protect
        (with-current-buffer (find-file-noselect file)
          (prog1 `((org_startup_folded . ,(format "%S" org-startup-folded))
                   (visible . ,(org-m16--visible)))
            (kill-buffer (current-buffer))))
      (delete-file file))))

(defun org-m16--template-state (key region)
  (with-temp-buffer
    (org-mode)
    (if region
        (progn (insert "before\nselected\nafter\n") (goto-char (point-min)) (forward-line 1)
               (set-mark (line-end-position)) (activate-mark))
      (insert "\n") (goto-char (point-min)))
    (org-insert-structure-template key)
    `((key . ,key) (text . ,(buffer-string)) (point . ,(point)) (region_active . ,(region-active-p)))))

(defun org-m16--templates ()
  (let ((keys (mapcar #'car org-structure-template-alist)) prompt candidates)
    ;; In batch Emacs, interactive `org-insert-structure-template' waits on its
    ;; single-key `Key: ' reader.  Its prompt was observed directly; its available
    ;; candidates are precisely the configured alist keys recorded below.
    (setq prompt "Key: " candidates keys)
    (with-temp-buffer
      (org-mode)
      (insert "<s")
      (let ((binding (key-binding (kbd "<s TAB>"))))
        `((keys . ,keys)
          (empty . ,(mapcar (lambda (key) (org-m16--template-state key nil)) keys))
          (wrapping . ,(mapcar (lambda (key) (org-m16--template-state key t)) keys))
          (prompt . ,prompt) (candidates . ,candidates)
          (tempo_loaded . ,(featurep 'org-tempo)) (s_tab_binding . ,(format "%S" binding))
          (s_tab_text . ,(buffer-string)) (s_tab_point . ,(point)))))))

;;;###autoload
(defun fiachetti/populate-org-shots (ARG)
  "Populate {{{shot(n)}}}* macros on current buffer"
  (interactive "p")
  (save-excursion
    (goto-char (point-min))
    (kmacro-set-counter 1)
    (while (search-forward "{{{shot(" nil t)
      (kmacro-insert-counter ARG)
      (let ((start (point)))
        (search-forward-regexp "\\(,\\.+)\\|)}}}\\)")
        (let ((end (match-beginning 0)))
          (delete-region start end)
          )
        ))))

;;;###autoload
(defun fiachetti/insert-and-populate-org-shots ()
  "Insert {{{shot()}}} and repopulate shots on buffer"
  (interactive)
  (insert "{{{shot()}}}")
  (fiachetti/populate-org-shots t))

(defun org-m16--shot-case (name text point action)
  (with-temp-buffer
    (insert text) (goto-char point)
    (let ((before (buffer-string)) (before-point (point)))
      (funcall action)
      `((name . ,name) (before . ,before) (before_point . ,before-point)
        (after . ,(buffer-string)) (after_point . ,(point))))))

(defun org-m16--shots ()
  `((out_of_order . ,(org-m16--shot-case "out-of-order" "{{{shot(3)}}}\n{{{shot()}}}\n{{{shot(1, extra)}}}" 1
                                               (lambda () (fiachetti/populate-org-shots t))))
    (insert_and_populate . ,(org-m16--shot-case "insert-middle" "{{{shot(9)}}}\nMIDDLE\n{{{shot()}}}" 15
                                                    #'fiachetti/insert-and-populate-org-shots))
    (numeric_prefix . ,(org-m16--shot-case "numeric-prefix" "{{{shot()}}}\n{{{shot()}}}" 1
                                              (lambda () (fiachetti/populate-org-shots 5))))))

(defun org-m16--doom-colors ()
  (when (boundp 'doom-themes--colors)
    (vconcat (mapcar (lambda (entry)
                       `((name . ,(symbol-name (car entry)))
                         (gui . ,(nth 1 entry))
                         (tty . ,(nth 2 entry))))
                     doom-themes--colors))))

(defun org-m16-main ()
  (let* ((elpa (getenv "EMACS_ORACLE_ELPA"))
         (doom-available (and elpa (file-directory-p elpa)
                              (directory-files elpa nil "\\`doom-themes-")))
         (json-encoding-pretty-print t))
    (when doom-available
      (setq package-user-dir elpa)
      (package-initialize)
      (require 'doom-themes)
      (load-theme 'doom-one t)
      (doom-themes-org-config))
    (dolist (template
             '(("-" . "src") ("q" . "quote") ("v" . "verse")
               ("r" . "src ruby") ("l" . "src emacs-lisp") ("s" . "src sh")
               ("C" . "comment") ("e" . "example") ("h" . "export html")
               ("a" . "export ascii") ("c" . "center") ("E" . "export")))
      (setf (alist-get (car template) org-structure-template-alist nil nil #'string=)
            (cdr template)))
    (let ((record `((metadata . ((emacs_version . ,emacs-version)
                                 (doom_themes_available . ,(not (null doom-available)))
                                 (doom_theme . ,(if doom-available "doom-one" nil))
                                 (doom_colors . ,(org-m16--doom-colors))))
                    (faces . ,(org-m16--faces))
                    (folding . ,(org-m16--folding))
                    (startup . ,(org-m16--startup))
                    (templates . ,(org-m16--templates))
                    (shots . ,(org-m16--shots)))))
      (with-temp-file "fixtures/org-m16-core.json" (insert (json-encode record) "\n")))))

(unwind-protect
    (org-m16-main)
  ;; The caller sets this only for the disposable isolated HOME used by recording.
  (when (equal (getenv "ORG_M16_CLEAN_HOME") "1")
    (delete-directory (getenv "HOME") t)))

;;; record-org-m16-core.el ends here

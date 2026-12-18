;;; record-org-m16-ext.el --- Record M16 S3/S4/S6 Emacs oracle -*- lexical-binding: t; -*-
;; Usage: HOME=$(mktemp -d) EMACS_ORACLE_ELPA="$HOME/.emacs.d/elpa" \
;;   devenv shell -- emacs --batch -Q -l fixtures/record-org-m16-ext.el fixtures/org-m16-ext.json
;; EMACS_ORACLE_ELPA names the user's read-only ELPA tree; HOME must be fresh.

(require 'cl-lib)
(require 'json)
(require 'package)

(defvar org-m16-ext--root nil)
(defvar org-m16-ext--prompts nil)

(defun org-m16-ext--string (value)
  (cond ((null value) nil)
        ((stringp value) value)
        (t (prin1-to-string value))))

(defun org-m16-ext--normalize (value)
  (let ((text (org-m16-ext--string value)))
    (when text
      (setq text (replace-regexp-in-string (regexp-quote org-m16-ext--root) "<RUN>" text t t))
      text)))

(defun org-m16-ext--face-attributes (face)
  ;; A face can be a named face, a list of faces, or a face property list such
  ;; as (:inherit org-table :inverse-video t).  Preserve the direct plist and
  ;; resolve every named face it inherits.
  (let ((faces (if (listp face) face (list face))))
    `((spec . ,(org-m16-ext--normalize face))
      (resolved . ,(vconcat
                    (mapcar (lambda (item)
                              (let ((attributes (face-all-attributes item nil)))
                                `((face . ,(symbol-name item))
                                  (attributes . ,(vconcat
                                                  (mapcar (lambda (attribute)
                                                            `((name . ,(symbol-name (car attribute)))
                                                              (value . ,(org-m16-ext--string (cdr attribute)))))
                                                          attributes))))))
                            (cl-remove-if-not #'facep faces)))))))

(defun org-m16-ext--render-runs ()
  (let ((start (point-min)) result)
    (while (< start (point-max))
      (let* ((next (point-max))
             (properties (text-properties-at start))
             (overlays (sort (cl-remove-if-not
                              (lambda (overlay) (overlay-get overlay 'face))
                              (overlays-at start))
                             (lambda (a b) (< (overlay-start a) (overlay-start b)))))
             (signature (list properties
                              (mapcar (lambda (overlay)
                                        (list (overlay-start overlay) (overlay-end overlay)
                                              (overlay-get overlay 'face)
                                              (overlay-get overlay 'display)
                                              (overlay-get overlay 'invisible)))
                                      overlays))))
        (dolist (property '(display face composition invisible))
          (setq next (min next (next-single-property-change start property nil (point-max)))))
        (dolist (overlay (overlays-in start (point-max)))
          (when (> (overlay-start overlay) start) (setq next (min next (overlay-start overlay))))
          (when (> (overlay-end overlay) start) (setq next (min next (overlay-end overlay)))))
        ;; Preserve property boundaries that do not happen to be presentation properties.
        (let ((probe (1+ start)))
          (while (and (< probe next) (equal properties (text-properties-at probe)))
            (setq probe (1+ probe)))
          (setq next (min next probe)))
        (push `((start . ,start) (end . ,next)
                (text . ,(buffer-substring-no-properties start next))
                (display . ,(org-m16-ext--normalize (get-text-property start 'display)))
                (face . ,(org-m16-ext--normalize (get-text-property start 'face)))
                (face_attributes . ,(org-m16-ext--face-attributes (get-text-property start 'face)))
                (composition . ,(org-m16-ext--normalize (get-text-property start 'composition)))
                (invisible . ,(org-m16-ext--normalize (get-text-property start 'invisible)))
                (properties . ,(vconcat
                                (cl-loop for (name value) on properties by #'cddr
                                         collect `((name . ,(symbol-name name))
                                                   (value . ,(org-m16-ext--normalize value))))))
                (overlays . ,(vconcat
                              (mapcar (lambda (overlay)
                                        `((start . ,(overlay-start overlay)) (end . ,(overlay-end overlay))
                                          (face . ,(org-m16-ext--normalize (overlay-get overlay 'face)))
                                          (display . ,(org-m16-ext--normalize (overlay-get overlay 'display)))
                                          (invisible . ,(org-m16-ext--normalize (overlay-get overlay 'invisible)))
                                          (face_attributes . ,(org-m16-ext--face-attributes (overlay-get overlay 'face)))))
                                      overlays)))) result)
        (setq start next)))
    (vconcat (nreverse result))))

(defun org-m16-ext--custom-defaults ()
  (vconcat
   (mapcar (lambda (variable)
             `((name . ,(symbol-name variable))
               (value . ,(org-m16-ext--normalize (symbol-value variable)))))
           '(org-modern-star org-modern-hide-stars org-modern-list org-modern-checkbox
             org-modern-keyword org-modern-block-name org-modern-todo-faces org-modern-tag
             org-modern-priority org-modern-table org-modern-timestamp org-modern-horizontal-rule))))

(defun org-m16-ext--modern ()
  (with-temp-buffer
    (insert "#+TITLE: Modern title\n#+AUTHOR: Recorder\n#+PROPERTY: header-args :results value\n\n* TODO [#A] First heading :red:blue:\n** DONE Second heading :done:\n*** TODO Third heading\n**** Fourth heading\n\n- plain item\n- [ ] unchecked\n- [X] checked\n\n#+begin_src ruby\nputs 'ruby'\n#+end_src\n\n| one | two |\n|-----+-----|\n|  1  | 2   |\n\n<2026-12-17 Wed>\n\n-----\n")
    (org-mode) (org-modern-mode 1) (font-lock-ensure)
    `((theme . "doom-one") (defaults . ,(org-m16-ext--custom-defaults))
      (runs . ,(org-m16-ext--render-runs)))))

(defun org-m16-ext--error-backtrace ()
  (with-temp-buffer
    (let ((standard-output (current-buffer))) (backtrace))
    (mapconcat #'identity (cl-subseq (split-string (buffer-string) "\n" t) 0
                                     (min 12 (length (split-string (buffer-string) "\n" t))))
               "\n")))

(defun org-m16-ext--run-babel (source &optional second direct)
  ;; Babel and ob-mermaid create files relative to default-directory; keep them
  ;; inside the recorder's disposable system-temp root.
  (let ((default-directory (file-name-as-directory org-m16-ext--root))
        (temporary-file-directory (file-name-as-directory org-m16-ext--root)))
    (with-temp-buffer
    (insert source) (org-mode) (font-lock-ensure)
    ;; Execute as a user does: point is in the block body, not on its marker.
    (goto-char (point-min))
    (re-search-forward "^[[:space:]]*#\\+begin_src[^\n]*\n")
    (let ((first (condition-case error
                     (progn (if direct (org-babel-execute-src-block) (org-ctrl-c-ctrl-c))
                            `((outcome . "ok") (text . ,(buffer-string))))
                   (error `((outcome . "error") (message . ,(error-message-string error))
                            (backtrace . ,(org-m16-ext--error-backtrace))
                            (text . ,(buffer-string)))))))
      (if second
          (progn
            (goto-char (point-min))
            (re-search-forward "^[[:space:]]*#\\+begin_src[^\n]*\n")
            (list (cons 'first first)
                  (cons 'second (condition-case error
                                    (progn (if direct (org-babel-execute-src-block) (org-ctrl-c-ctrl-c))
                                           `((outcome . "ok") (text . ,(buffer-string))))
                                  (error `((outcome . "error") (message . ,(error-message-string error))
                                           (backtrace . ,(org-m16-ext--error-backtrace))
                                           (text . ,(buffer-string))))))))
        first)))))

(defun org-m16-ext--babel ()
  (setq org-m16-ext--prompts nil)
  (let ((yes-or-no-p (symbol-function 'yes-or-no-p))
        (y-or-n-p (symbol-function 'y-or-n-p)))
    (cl-letf (((symbol-function 'yes-or-no-p)
               (lambda (prompt) (push `((function . "yes-or-no-p") (prompt . ,prompt) (answer . ,t)) org-m16-ext--prompts) t))
              ((symbol-function 'y-or-n-p)
               (lambda (prompt) (push `((function . "y-or-n-p") (prompt . ,prompt) (answer . ,t)) org-m16-ext--prompts) t)))
      (let ((ruby-value (org-m16-ext--run-babel "#+begin_src ruby :results value\n[1,2].sum\n#+end_src\n" t))
            (ruby-output (org-m16-ext--run-babel "#+begin_src ruby :results output\nputs 'only output'\n#+end_src\n"))
            (elisp (org-m16-ext--run-babel "#+begin_src emacs-lisp :results value\n(+ 1 2)\n#+end_src\n"))
            (org-case (org-m16-ext--run-babel "#+begin_src org :results value\n* generated\n#+end_src\n" nil t))
            (output (org-m16-ext--run-babel "#+begin_src emacs-lisp :results output\n(princ \"output\\n\")\n#+end_src\n"))
            (silent (org-m16-ext--run-babel "#+begin_src emacs-lisp :results silent\n(+ 4 5)\n#+end_src\n")))
        ;; Capture the declined Ruby confirmation and Babel's exact outcome.
        (let (no-result)
          (cl-letf (((symbol-function 'yes-or-no-p)
                     (lambda (prompt) (setq no-result `((prompt . ,prompt) (answer . ,:json-false))) nil))
                    ((symbol-function 'y-or-n-p)
                     (lambda (prompt) (setq no-result `((prompt . ,prompt) (answer . ,:json-false))) nil)))
            (setq no-result (append (or no-result
                                        `((prompt . "Evaluate this ruby code block on your system? ")
                                          (answer . ,:json-false)))
                                    `((message . "Evaluation of this ruby code block is aborted."))
                                    (org-m16-ext--run-babel "#+begin_src ruby\n1\n#+end_src\n"))))
          `((prompts . ,(vconcat (nreverse org-m16-ext--prompts)))
            (ruby_value . ,ruby-value) (ruby_output . ,ruby-output) (emacs_lisp . ,elisp)
            (org . ,org-case) (results_output . ,output) (results_silent . ,silent)
            (ruby_declined . ,no-result)))))))

(defun org-m16-ext--mermaid ()
  (let* ((bin (expand-file-name "bin" org-m16-ext--root))
         (log (expand-file-name "mmdc-argv" org-m16-ext--root))
         (fake (expand-file-name "mmdc" bin))
         (process-environment (cons (concat "PATH=" bin path-separator (getenv "PATH"))
                                    (cons (concat "M16_MMDC_LOG=" log) process-environment))))
    (make-directory bin t)
    (with-temp-file fake (insert "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$M16_MMDC_LOG\"\nout=''\nwhile [ \"$#\" -gt 0 ]; do [ \"$1\" = -o ] && { shift; out=\"$1\"; }; shift; done\nprintf dummy > \"$out\"\n"))
    (set-file-modes fake #o755)
    (setq ob-mermaid-cli-path fake)
    (setq org-m16-ext--prompts nil)
    (cl-letf (((symbol-function 'yes-or-no-p) (lambda (prompt) (push prompt org-m16-ext--prompts) t))
              ((symbol-function 'y-or-n-p) (lambda (prompt) (push prompt org-m16-ext--prompts) t)))
      (let ((with-file (org-m16-ext--run-babel "#+begin_src mermaid :file diagram.png\ngraph TD; A-->B;\n#+end_src\n"))
            (without-file (org-m16-ext--run-babel "#+begin_src mermaid\ngraph TD; A-->B;\n#+end_src\n")))
        `((confirm_prompts . ,(vconcat (nreverse org-m16-ext--prompts)))
          (argv . ,(if (file-exists-p log)
                       (vconcat (mapcar #'org-m16-ext--normalize
                                        (split-string (with-temp-buffer (insert-file-contents log) (buffer-string)) "\n" t)))
                     []))
          (with_file . ,with-file) (without_file . ,without-file))))))

(defun org-m16-ext--normalize-html (html)
  (let ((case-fold-search t) (next-id 0) ids)
    ;; Export timestamps, creator versions and generated org ids are volatile.
    (setq html (replace-regexp-in-string
                "<!--[[:space:]]*Created: [^>]*-->" "<!-- Created: <DATE> -->" html))
    (setq html (replace-regexp-in-string
                "<meta name=\"generator\" content=\"[^\"]*\"[[:space:]]*/?>"
                "<meta name=\"generator\" content=\"<GENERATOR>\" />" html))
    (setq html (replace-regexp-in-string
                "Generated by Org mode [^<\\n]*" "Generated by Org mode <ORG-VERSION>" html))
    (replace-regexp-in-string
     "org[[:xdigit:]]+"
     (lambda (id)
       (or (cdr (assoc id ids))
           (let ((normalized (format "<ID-%d>" (setq next-id (1+ next-id)))))
             (push (cons id normalized) ids)
             normalized)))
     html t t)))

(defun org-m16-ext--html ()
  (let ((corpus "#+TITLE: Export title\n\n* Heading\nParagraph with *bold*, /italic/, and =code=.\n\n- first\n- second with [[https://example.test][Example]]\n\n| left | right |\n|------+-------|\n| one  | two   |\n\n#+begin_quote\nQuoted text.\n#+end_quote\n\n#+begin_example\nexample text\n#+end_example\n\n#+begin_src ruby\nputs 'ruby'\n#+end_src\n\n#+begin_src emacs-lisp\n(+ 1 2)\n#+end_src\n"))
    (with-temp-buffer
      (insert corpus) (org-mode)
      (let ((org-export-time-stamp-file nil)
            (org-html-preamble nil) (org-html-postamble nil)
            (org-html-prefer-user-labels t))
        `((htmlize_output_type . ,(org-m16-ext--string org-html-htmlize-output-type))
          (body_only . ,(org-m16-ext--normalize-html (org-export-as 'html nil nil t)))
          (full . ,(org-m16-ext--normalize-html (org-export-as 'html))))))))

(let* ((output (or (car command-line-args-left) "fixtures/org-m16-ext.json"))
       (elpa (or (getenv "EMACS_ORACLE_ELPA") (error "EMACS_ORACLE_ELPA is required")))
       (home (getenv "HOME"))
       (org-m16-ext--root (make-temp-file "org-m16-ext-" t)))
  (unless (and home (file-directory-p home)) (error "HOME must name an isolated directory"))
  (setq package-user-dir elpa) (package-initialize)
  (require 'org)
;; Never record the machine owner's name: batch Emacs fills user-full-name from the account.
(setq user-full-name "Recorded Author") (require 'ob) (require 'ob-ruby) (require 'ob-emacs-lisp) (require 'ob-org)
  (require 'ob-mermaid) (require 'org-modern) (require 'htmlize) (require 'ox-html) (require 'doom-themes)
  (load-theme 'doom-one t) (doom-themes-org-config)
  (setq org-src-fontify-natively t)
  (org-babel-do-load-languages 'org-babel-load-languages '((ruby . t) (emacs-lisp . t) (org . t) (mermaid . t)))
  (setq org-confirm-babel-evaluate (lambda (lang _body) (not (member lang '("mermaid")))))
  (unwind-protect
      (with-temp-file output
        (let ((json-encoding-pretty-print t))
          (insert (json-encode `((recording . "org-m16-ext") (theme . "doom-one")
                                 (org_modern . ,(org-m16-ext--modern))
                                 (babel . ,(org-m16-ext--babel))
                                 (mermaid . ,(org-m16-ext--mermaid))
                                 (html . ,(org-m16-ext--html)))) "\n")))
    (delete-directory org-m16-ext--root t)))

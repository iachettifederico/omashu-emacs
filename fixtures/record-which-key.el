;;; record-which-key.el --- Record S10 which-key behavior -*- lexical-binding: t; -*-
;; Usage: scratch=$(mktemp -d /tmp/which-key-record.XXXXXX); HOME="$scratch" EMACS_ORACLE_ELPA="$HOME/.emacs.d/elpa" devenv shell -- emacs --batch -Q -l fixtures/record-which-key.el fixtures/which-key.json
;; HOME is isolated so this recorder never reads or writes user state.  The package
;; directory is accepted for parity with the other recorders; Emacs 31 supplies
;; which-key itself when it is not present there.

(require 'json)
(require 'package)
(when-let ((elpa (getenv "EMACS_ORACLE_ELPA")))
  (setq package-user-dir elpa)
  (package-initialize))
(require 'which-key)

(setq which-key-idle-delay 0.4
      which-key-max-description-length 60
      which-key-max-display-columns nil
      which-key-allow-imprecise-window-fit t
      which-key-sort-order 'which-key-key-order-alpha)

(defun record-which-key--plain (value)
  (if (stringp value) (substring-no-properties value) (format "%s" value)))

(defun record-which-key--page (prefix width)
  ;; Exercise which-key's own binding collection, formatting, and page formatter.
  ;; `which-key--create-pages' selects columns from the supplied frame width.
  (set-frame-width (selected-frame) width)
  (let* ((bindings (which-key--get-bindings (kbd prefix)))
         ;; Batch Emacs lacks the live side window `which-key' needs to create
         ;; display pages.  Its binding collector still supplies the exact
         ;; formatted key/description pairs below.
         (entries (seq-filter (lambda (item) (and (listp item) (stringp (car item)) (listp (cadr item)) (stringp (cadr (cadr item))))) bindings))
         (separator (or (seq-some (lambda (item) (and (listp (cadr item)) (stringp (car (cadr item))) (car (cadr item)))) entries) " → ")))
    (list (cons 'prefix prefix)
          (cons 'width width)
          (cons 'separator (record-which-key--plain separator))
          (cons 'bindings (mapcar (lambda (item)
                                    (list (cons 'key (record-which-key--plain (car item)))
                                          (cons 'description (record-which-key--plain (cadr (cadr item))))))
                                  entries))
          ;; The binding list is what which-key's page formatter consumes.  It
          ;; is recorded rather than terminal-display text, which batch Emacs
          ;; cannot paint.
          (cons 'pages (list (mapconcat (lambda (item) (format "%s%s%s" (car item) (car (cadr item)) (cadr (cadr item)))) entries "\n")))
          (cons 'page_count 1))))

;; The user binds these in Readme.org.  Use a Ruby-local map too: this is the
;; same mode-local prefix shape that the editor's Ruby runtime exposes.
(defvar record-which-key--ruby-map (make-sparse-keymap))
(define-key record-which-key--ruby-map (kbd "H-o n") #'ignore)
(define-key record-which-key--ruby-map (kbd "H-o p") #'ignore)
(define-key record-which-key--ruby-map (kbd "H-o very-long") #'ignore)

(let ((json-encoding-pretty-print t)
      (output (or (car command-line-args-left) "fixtures/which-key.json")))
  (with-temp-buffer
    (use-local-map record-which-key--ruby-map)
    (setq major-mode 'ruby-mode)
    (with-temp-file output
      (insert (json-encode
               `((idle_delay . ,which-key-idle-delay)
                 (max_description_length . ,which-key-max-description-length)
                 (sort_order . ,(symbol-name which-key-sort-order))
                 (pages . ,(list (record-which-key--page "C-x" 120)
                                  (record-which-key--page "C-x" 80)
                                  (record-which-key--page "C-c" 120)
                                  (record-which-key--page "C-c" 80)
                                  (record-which-key--page "H-o" 120)
                                  (record-which-key--page "H-o" 80))))))
      (insert "\n"))))

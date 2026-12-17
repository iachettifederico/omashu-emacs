;;; record-bookmarks.el --- Batch record bookmark commands through execute-kbd-macro -*- lexical-binding: t; -*-
;; Run with an isolated HOME and externally supplied, read-only Consult package:
;; HOME=$(mktemp -d) EMACS_ORACLE_ELPA="$ORIG_HOME/.emacs.d/elpa" env -u GIT_EDITOR \
;;   devenv shell -- emacs --batch -Q -l fixtures/record-bookmarks.el fixtures/bookmarks.json

(require 'json)
(require 'package)

(setq package-user-dir (expand-file-name ".cache/ivy-elpa" default-directory))
(package-initialize)
(require 'ivy)

(let ((elpa (getenv "EMACS_ORACLE_ELPA")))
  (unless (and elpa (file-directory-p elpa))
    (error "EMACS_ORACLE_ELPA must name the read-only Emacs package directory"))
  (dolist (directory (directory-files elpa t "\\`consult-"))
    (add-to-list 'load-path directory)))
(require 'consult)
(ivy-mode 1)

(defvar bookmarks-record--set-prompt nil)
(defvar bookmarks-record--set-default nil)
(defvar bookmarks-record--consult-prompt nil)
(defvar bookmarks-record--consult-candidates nil)

(defun bookmarks-record--capture-set-prompt ()
  ;; This hook runs when the initial bookmark-set minibuffer opens, before the
  ;; keyboard macro supplies its name.  Consult's later minibuffer does not
  ;; replace this first capture.
  (unless bookmarks-record--set-prompt
    (setq bookmarks-record--set-prompt
          (buffer-substring-no-properties (point-min) (minibuffer-prompt-end))
          bookmarks-record--set-default minibuffer-default)))

(defun bookmarks-record--ivy-read (original prompt collection &rest arguments)
  ;; consult-bookmark supplies bookmark names as the collection.  Capture the
  ;; public candidate strings without forcing Consult's lazy collection object.
  (setq bookmarks-record--consult-prompt prompt
        bookmarks-record--consult-candidates (bookmark-all-names))
  (apply original prompt collection arguments))

(defun bookmarks-record--point () (1- (point)))

(defun bookmarks-record--path (path)
  (replace-regexp-in-string (regexp-quote temporary-file-directory) "<RUN>" path))

(let* ((out-file (expand-file-name (or (car command-line-args-left) "fixtures/bookmarks.json") default-directory))
       (file (expand-file-name "bookmark-record.txt" temporary-file-directory))
       (json-encoding-pretty-print t))
  (with-temp-file file (insert "alpha\nbeta\ngamma\n"))
  (find-file file)
  (goto-char (+ (point-min) 8))
  (global-set-key (kbd "H-0") #'consult-bookmark)
  (global-set-key (kbd "H-)") #'bookmark-set)
  (add-hook 'minibuffer-setup-hook #'bookmarks-record--capture-set-prompt)
  (advice-add 'ivy-read :around #'bookmarks-record--ivy-read)
  (unwind-protect
      (progn
        (execute-kbd-macro (kbd "H-) named RET"))
        (let ((set `((prompt . ,bookmarks-record--set-prompt)
                     (default . ,bookmarks-record--set-default)
                     (file . ,(bookmarks-record--path (bookmark-get-filename "named")))
                     (position . ,(bookmark-get-position "named"))
                     (point . ,(bookmarks-record--point)))))
          (goto-char (point-min))
          (execute-kbd-macro (kbd "H-0 named RET"))
          (let ((jump `((prompt . ,bookmarks-record--consult-prompt)
                        (candidates . ,bookmarks-record--consult-candidates)
                        (file . ,(bookmarks-record--path buffer-file-name))
                        (point . ,(bookmarks-record--point)))))
            (goto-char (+ (point-min) 12))
            (execute-kbd-macro (kbd "H-) named RET"))
            (with-temp-file out-file
              (insert (json-encode
                       `((set . ,set)
                         (jump . ,jump)
                         (overwrite . ((file . ,(bookmarks-record--path (bookmark-get-filename "named")))
                                       (position . ,(bookmark-get-position "named"))
                                       (count . ,(length bookmark-alist))
                                       (point . ,(bookmarks-record--point))))))
                      "\n")))))
    (remove-hook 'minibuffer-setup-hook #'bookmarks-record--capture-set-prompt)
    (advice-remove 'ivy-read #'bookmarks-record--ivy-read)))

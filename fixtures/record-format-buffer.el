;;; record-format-buffer.el --- Batch record format/reindent commands -*- lexical-binding: t; -*-
;; Run with an isolated HOME:
;; HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q \
;;   -l fixtures/record-format-buffer.el fixtures/format-buffer.json

(require 'json)
(load-file (expand-file-name "fixtures/format-buffer-support.el" default-directory))

(defconst format-buffer-record-point "▮")

(defun format-buffer-record-settings ()
  ;; Readme.org § Indentation, verbatim.
  (setq indent-tabs-mode nil)
  (setq-default indent-tabs-mode nil)
  (setq c-basic-offset 2)
  (setq tab-width 2)
  (setq web-mode-markup-indent-offset 2)
  (setq web-mode-css-indent-offset 2)
  (setq web-mode-code-indent-offset 2)
  (setq css-indent-offset 2)
  (setq js-indent-level 2)
  (setq coffee-tab-width 2)
  (setq typescript-indent-level 2))

(defun format-buffer-record-insert (text)
  (insert text)
  (goto-char (point-min))
  (if (search-forward format-buffer-record-point nil t)
      (progn (replace-match "") (goto-char (point)))
    (goto-char (point-max))))

(defun format-buffer-record-render ()
  (let ((text (buffer-string)) (point (1- (point))))
    (concat (substring text 0 point) format-buffer-record-point (substring text point))))

(defun format-buffer-record-case (name mode before keys)
  (with-temp-buffer
    (switch-to-buffer (current-buffer))
    (funcall mode)
    (format-buffer-record-settings)
    (format-buffer-record-insert before)
    (execute-kbd-macro (kbd keys))
    `((name . ,name) (mode . ,(symbol-name mode)) (keys . ,keys)
      (before . ,before) (after . ,(format-buffer-record-render))
      (message . ,(current-message)))))

(let* ((out-file (or (car command-line-args-left) "fixtures/format-buffer.json"))
       (json-encoding-pretty-print t))
  (global-set-key (kbd "H-=") #'fiachetti/format-buffer)
  (global-set-key (kbd "H-+") #'fiachetti/reindent-buffer)
  (with-temp-file out-file
    (insert
     (json-encode
      (vconcat
       (list
        (format-buffer-record-case "ruby reindent strips whitespace and untabifies" 'ruby-mode "if true  \n\tputs :ok   ▮\nend\t  " "H-+")
        (format-buffer-record-case "javascript reindent strips whitespace and untabifies" 'js-mode "if (true) {  \n\tvalue();   ▮\n}\t  " "H-+")
        (format-buffer-record-case "json reindent strips whitespace and untabifies" 'js-json-mode "{  \n\t\"a\": 1   ▮\n}\t  " "H-+")
        (format-buffer-record-case "css reindent strips whitespace and untabifies" 'css-mode "a {  \n\tcolor: red;   ▮\n}\t  " "H-+")
        (format-buffer-record-case "format falls back to reindent" 'ruby-mode "if true  \n\tputs :ok   ▮\nend\t  " "H-="))))
     "\n")))

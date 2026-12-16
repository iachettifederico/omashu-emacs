;;; record-indentation.el --- Record indentation defaults from real Emacs -*- lexical-binding: t; -*-
;;
;; Run with an isolated HOME:
;; HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q \
;;   -l fixtures/record-indentation.el fixtures/indentation.json

(require 'json)

(defconst indentation-record-point "▮")

(defun indentation-record-settings ()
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

(defun indentation-record-render ()
  (let ((text (buffer-string)) (point (1- (point))))
    (concat (substring text 0 point) indentation-record-point (substring text point))))

(defun indentation-record-insert (text)
  (insert text)
  (goto-char (point-min))
  (if (search-forward indentation-record-point nil t)
      (progn (replace-match "") (goto-char (point)))
    (goto-char (point-max))))

(defun indentation-record-case (name mode before action)
  (with-temp-buffer
    (funcall mode)
    (indentation-record-settings)
    (indentation-record-insert before)
    (pcase action
      ('tab (call-interactively #'indent-for-tab-command))
      ('return (call-interactively #'newline))
      ('indent-region (indent-region (point-min) (point-max))))
    `((name . ,name) (mode . ,(symbol-name mode)) (action . ,(symbol-name action))
      (before . ,before) (after . ,(indentation-record-render)))))

(defun indentation-record-columns ()
  (with-temp-buffer
    (fundamental-mode)
    (indentation-record-settings)
    (insert "ab\tc")
    (goto-char (point-min))
    (forward-char 2)
    (let ((after-prefix (current-column)))
      (forward-char 1)
      (let ((after-tab (current-column)))
        (forward-char 1)
        `((text . "ab\tc") (after_prefix . ,after-prefix) (after_tab . ,after-tab)
          (after_suffix . ,(current-column)))))))

(let* ((out-file (or (car command-line-args-left) "fixtures/indentation.json"))
       (languages '((ruby ruby-mode "if true\n▮puts :value\nend" "if true\n  puts :value▮\nend" "if true\nputs :value\nend")
                    (javascript js-mode "if (true) {\n▮value();\n}" "if (true) {\n  value();▮\n}" "if (true) {\nvalue();\n}")
                    (css css-mode "a {\n▮color: red;\n}" "a {\n  color: red;▮\n}" "a {\ncolor: red;\n}")
                    (json js-json-mode "{\n▮\"a\": 1\n}" "{\n  \"a\": 1▮\n}" "{\n\"a\": 1\n}")
                    (html html-mode "<div>\n▮<span>x</span>\n</div>" "<div>\n  <span>x</span>▮\n</div>" "<div>\n<span>x</span>\n</div>")
                    (text fundamental-mode "  ▮text" "  text▮" "  text")))
       cases)
  (setq command-line-args-left nil)
  (dolist (language languages)
    (pcase-let ((`(,name ,mode ,tab-before ,return-before ,region-before) language))
      (push (indentation-record-case (format "%s tab" name) mode tab-before 'tab) cases)
      (push (indentation-record-case (format "%s return" name) mode return-before 'return) cases)
      (push (indentation-record-case (format "%s indent region" name) mode region-before 'indent-region) cases)))
  (let ((json-encoding-pretty-print t))
    (with-temp-file out-file
      (insert (json-encode `((cases . ,(vconcat (nreverse cases)))
                            (literal_tab . ,(indentation-record-columns)))) "\n"))))

;;; format-buffer-support.el --- User formatting commands copied verbatim -*- lexical-binding: t; -*-

(defvar-local fiachetti/format-buffer-function nil
  "Buffer-local formatter used before generic formatting fallbacks.")

(defun fiachetti/format-buffer ()
  "Format the current buffer using the best available method."
  (interactive)
  (cond
   ((functionp fiachetti/format-buffer-function)
    (funcall fiachetti/format-buffer-function))
   ((and (boundp 'lsp-mode) lsp-mode
         (fboundp 'lsp-format-buffer))
    (lsp-format-buffer))
   ((derived-mode-p 'org-mode)
    (org-align-tags t)
    (message "Formatted Org buffer."))
   (t
    (fiachetti/reindent-buffer)
    (message "Reindented buffer."))))

(defun fiachetti/reindent-buffer ()
  "Clean up and indent the current buffer.

Removes trailing whitespace, indents all lines, and converts tabs to spaces."
  (interactive)
  (save-excursion
    (delete-trailing-whitespace)
    (indent-region (point-min) (point-max))
    (untabify (point-min) (point-max))))

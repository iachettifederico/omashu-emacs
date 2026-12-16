;;; parent-directories-support.el --- User parent directory hook for M12 S3 -*- lexical-binding: t; -*-

(fset 'yes-or-no-p 'y-or-n-p)

(defun fiachetti/make-parent-directory ()
  "Create parent directory for the current file if it does not exist.

This runs from `find-file-not-found-functions` and is safe to call
only when `buffer-file-name` is non-nil."
  (let ((parent (file-name-directory (or buffer-file-name ""))))
    (when (and parent (not (file-exists-p parent)))
      (make-directory parent t))))

(add-hook 'find-file-not-found-functions
          #'fiachetti/make-parent-directory)

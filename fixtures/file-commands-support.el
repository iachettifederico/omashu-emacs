;;; file-commands-support.el --- User file command definitions for M12 S2 -*- lexical-binding: t; -*-

(fset 'yes-or-no-p 'y-or-n-p)

(defun fiachetti/delete-file-and-buffer ()
  "Delete the file visited by the current buffer, without using Git."
  (interactive)
  (let ((filename (buffer-file-name)))
    (when (and filename
               (file-exists-p filename)
               (yes-or-no-p (format "Really delete '%s'?" filename)))
      (delete-file filename)
      (kill-current-buffer)
      (message "Deleted %s" filename))))

(defun fiachetti/rename-current-file ()
  "Rename current file and buffer."
  (interactive)
  (let* ((old-name (buffer-file-name))
         (new-name (read-file-name "Rename to: " old-name)))
    ;; vc-rename-file moves the file and updates the buffer itself.
    (if (vc-backend old-name)
        (vc-rename-file old-name new-name)
      (rename-file old-name new-name 1)
      (set-visited-file-name new-name t t))
    (message "Renamed to %s" new-name)))

(defun fiachetti/copy-file-path ()
  "Copy the current file path to the clipboard."
  (interactive)
  (let ((path (or (buffer-file-name) default-directory)))
    (kill-new path)
    (message "Copied: %s" path)))

(defun fiachetti/copy-file-name ()
  "Copy the name of the current file (without the path) to the clipboard."
  (interactive)
  (let ((name (file-name-nondirectory (or (buffer-file-name) ""))))
    (kill-new name)
    (message "Copied: %s" name)))

(defun fiachetti/change-file-mode ()
  "Change the permissions (mode) of the current file."
  (interactive)
  (when-let* ((file (buffer-file-name)))
    (let* ((modes (file-modes file))
           (current-mode (file-modes-number-to-symbolic modes))
           (new-mode (read-string (format "chmod (was %s): " current-mode))))
      ;; Relative specs like "u+x" are applied on top of the current modes.
      (set-file-modes file (file-modes-symbolic-to-number new-mode modes))
      (message "Changed mode to %s for %s" new-mode file))))

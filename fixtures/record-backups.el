;;; record-backups.el --- Record M12 S4 backups from real Emacs -*- lexical-binding: t; -*-
;; Usage: env -u GIT_EDITOR devenv shell -- emacs --batch -Q -l fixtures/record-backups.el

(require 'json)
(require 'seq)
(require 'cl-lib)

(defconst backups-record--home
  (or (getenv "HOME") (error "record-backups.el requires an isolated HOME")))
(defconst backups-record--data (expand-file-name ".omashu-emacs" backups-record--home))
(setq user-emacs-directory (file-name-as-directory backups-record--data))
(make-directory user-emacs-directory t)
(defconst backups-record--root
  (progn (make-directory ".cache" t)
         (make-temp-file (expand-file-name ".cache/omashu-emacs-backups-" default-directory) t)))

(defun backups-record--normalize (value root)
  (if (stringp value)
      (replace-regexp-in-string (regexp-quote root) "<ROOT>"
                                (replace-regexp-in-string "~/.omashu-emacs" "<DATA>"
                                                          (replace-regexp-in-string (regexp-quote backups-record--data) "<DATA>" value t t) t t) t t)
    value))

(defun backups-record--files (directory)
  (let* ((root (directory-file-name (file-name-directory directory)))
         (flat-root (replace-regexp-in-string "/" "!" root)))
    (sort (mapcar (lambda (name)
                    (let ((path (expand-file-name name directory)))
                      `((name . ,(replace-regexp-in-string (regexp-quote flat-root) "!<ROOT>" name t t))
                        (contents . ,(with-temp-buffer (insert-file-contents-literally path) (buffer-string))))))
                  (directory-files directory nil "^[^.].*" t))
          (lambda (left right) (string< (alist-get 'name left) (alist-get 'name right))))))

(defun backups-record--visit-save (file contents)
  (let ((buffer (find-file-noselect file)))
    (with-current-buffer buffer
      (erase-buffer) (insert contents) (basic-save-buffer))
    (kill-buffer buffer)))

(defun backups-record--case (name function)
  (let* ((root (expand-file-name name backups-record--root))
         (backup (expand-file-name "backups" root))
         (backup-directory-alist `(("." . ,backup)))
         (backup-by-copying t) (delete-old-versions t)
         (kept-new-versions 6) (kept-old-versions 2) (version-control t)
         (make-backup-files t) (messages nil) (result nil))
    (make-directory backup t)
    (cl-letf (((symbol-function 'message)
               (lambda (format-string &rest args)
                 (let ((text (apply #'format-message format-string args)))
                   (push text messages) text))))
      (setq result (funcall function root backup)))
    `((name . ,name)
      (messages . ,(vconcat (mapcar (lambda (message) (backups-record--normalize message root)) (nreverse messages))))
      (result . ,result))))

(let* ((results
        (list
         (backups-record--case "first-and-second-save"
           (lambda (root backup)
             (let ((file (expand-file-name "documents/note.txt" root)))
               (make-directory (file-name-directory file) t) (with-temp-file file (insert "before"))
               (let ((buffer (find-file-noselect file)))
                 (with-current-buffer buffer
                   (erase-buffer) (insert "after-first") (basic-save-buffer)
                   (let ((after-first (backups-record--files backup)))
                     (erase-buffer) (insert "after-second") (basic-save-buffer)
                     (let ((after-second (backups-record--files backup)))
                       (kill-buffer buffer)
                       `((after_first . ,(vconcat after-first))
                         (after_second . ,(vconcat after-second))))))))))
         (backups-record--case "reopen-and-retention"
           (lambda (root backup)
             (let ((file (expand-file-name "documents/note.txt" root)) (snapshots nil))
               (make-directory (file-name-directory file) t) (with-temp-file file (insert "initial"))
               (dotimes (visit 10)
                 (backups-record--visit-save file (format "save-%d" (1+ visit)))
                 (push `((visit . ,(1+ visit)) (files . ,(vconcat (backups-record--files backup))) ) snapshots))
               `((snapshots . ,(vconcat (nreverse snapshots)))))))
         (backups-record--case "new-file"
           (lambda (root backup)
             (let ((file (expand-file-name "new.txt" root)))
               (backups-record--visit-save file "new contents")
               `((files . ,(vconcat (backups-record--files backup)))))))
         (backups-record--case "copy-preserves-file-identity"
           (lambda (root backup)
             (let* ((target (expand-file-name "target.txt" root)) (link (expand-file-name "link.txt" root)))
               (with-temp-file target (insert "before")) (set-file-modes target #o640)
               (make-symbolic-link target link t)
               (let ((inode-before (file-attribute-inode-number (file-attributes target)))
                     (mode-before (file-modes target)))
                 (backups-record--visit-save link "after")
                 `((inode_same . ,(equal inode-before (file-attribute-inode-number (file-attributes target))))
                   (:diverge . "User L5: atomic save; hard links see a new inode")
                   (mode_same . ,(equal mode-before (file-modes target)))
                   (symlink_same . ,(backups-record--normalize (file-symlink-p link) root))
                   (files . ,(vconcat (backups-record--files backup))))))))
         (backups-record--case "unwritable-backup-directory"
           (lambda (root backup)
             (let ((file (expand-file-name "note.txt" root)))
               (with-temp-file file (insert "before"))
               (set-file-modes backup #o500)
               (unwind-protect
                   (progn (backups-record--visit-save file "after")
                          `((file_contents . ,(with-temp-buffer (insert-file-contents file) (buffer-string)))
                            (files . ,(vconcat (backups-record--files backup)))))
                 (set-file-modes backup #o700)))))
         (backups-record--case "both-backup-locations-unwritable"
           (lambda (root backup)
             (let ((file (expand-file-name "note.txt" root)))
               (with-temp-file file (insert "before"))
               (set-file-modes backup #o500) (set-file-modes backups-record--data #o500)
               (unwind-protect
                   (progn (backups-record--visit-save file "after")
                          `((file_contents . ,(with-temp-buffer (insert-file-contents file) (buffer-string)))
                            (files . ,(vconcat (backups-record--files backup)))))
                 (set-file-modes backup #o700) (set-file-modes backups-record--data #o700)))))))
       (json-encoding-pretty-print t))
  (with-temp-file (expand-file-name "backups.json" (file-name-directory (or load-file-name buffer-file-name)))
    (insert (json-encode (vconcat results)) "\n")))

;;; record-marginalia-m14.el --- Capture Marginalia fields and their faces -*- lexical-binding: t; -*-
(defconst record-marginalia-m14--repository
  (expand-file-name ".." (file-name-directory (or load-file-name buffer-file-name))))

(let ((args command-line-args-left))
  (setq command-line-args-left nil)
  (load (expand-file-name ".agents/skills/port-from-emacs/assets/capture-interactive.el"
                          record-marginalia-m14--repository) nil nil t)
  (setq command-line-args-left args))

(defun record-marginalia-m14--spans (text)
  (let ((at 0) spans)
    (while (< at (length text))
      (let* ((next (or (next-single-property-change at 'face text) (length text)))
             (face (get-text-property at 'face text)))
        (push `((start . ,at) (end . ,next) (face . ,(format "%s" face))) spans)
        (setq at next)))
    (vconcat (nreverse spans))))

(defun record-marginalia-m14-snapshot ()
  (with-current-buffer (window-buffer (active-minibuffer-window))
    (let* ((metadata (completion-metadata (minibuffer-contents)
                                          minibuffer-completion-table
                                          minibuffer-completion-predicate))
           (affixate (completion-metadata-get metadata 'affixation-function))
           (entries (and affixate (funcall affixate vertico--candidates)))
           (annotations
            (mapcar (lambda (entry)
                      (let ((candidate (nth 0 entry)) (annotation (or (nth 2 entry) "")))
                        (list (cons 'candidate (substring-no-properties
                                                (if (fboundp 'consult--tofu-strip)
                                                    (consult--tofu-strip candidate)
                                                  candidate)))
                              (cons 'text (substring-no-properties annotation))
                              (cons 'column (string-width candidate))
                              (cons 'spans (record-marginalia-m14--spans annotation)))))
                    entries)))
      `((annotations . ,(vconcat annotations))))))

(defun record-marginalia-m14-main (cases output &optional case-index)
  (set-frame-size (selected-frame) 120 30)
  (capture-interactive-main cases output case-index))

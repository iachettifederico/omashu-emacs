;;; record-server.el --- Batch Emacs 31 server oracle -*- lexical-binding: t; -*-
;; Usage: HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- \
;;   emacs --batch -Q -l fixtures/record-server.el
;;
;; record-server.sh owns an isolated HOME and supplies all SERVER_* paths.  The
;; timer below is the only simulated user: the shell only invokes emacsclient
;; and changes the control file after each client has connected.

(require 'cl-lib)
(require 'seq)
(require 'json)
(require 'server)

(defconst server-record--root (getenv "SERVER_RECORD_ROOT"))
(defconst server-record--control (getenv "SERVER_CONTROL_FILE"))
(defconst server-record--events (getenv "SERVER_EVENTS_FILE"))
(defconst server-record--ready (getenv "SERVER_READY_FILE"))
(defconst server-record--wait-file (getenv "SERVER_WAIT_FILE"))
(defvar server-record--last-command "")
(defvar server-record--answer nil)
(defvar server-record--prompts nil)
(defvar server-record--messages nil)
(defvar server-record--done nil)

(unless (and server-record--root server-record--control server-record--events
             server-record--ready server-record--wait-file)
  (error "record-server.el requires SERVER_RECORD_* and SERVER_WAIT_FILE"))

(setq server-socket-dir (getenv "SERVER_SOCKET_DIR")
      server-name (getenv "SERVER_NAME"))

(defun server-record--normalize (value)
  (if (stringp value)
      (replace-regexp-in-string
       (regexp-quote server-record--root) "<ROOT>"
       (replace-regexp-in-string
        (regexp-quote server-socket-dir) "<SOCKET>" value t t) t t)
    value))

(defun server-record--snapshot (&optional buffer)
  (let ((buffer (or buffer (current-buffer))))
    `((current_buffer . ,(buffer-name (current-buffer)))
      (buffer . ,(and (buffer-live-p buffer) (buffer-name buffer)))
      (live . ,(buffer-live-p buffer))
      (killed . ,(not (buffer-live-p buffer)))
      (modified . ,(and (buffer-live-p buffer)
                         (with-current-buffer buffer (buffer-modified-p))))
      (buried . ,(and (buffer-live-p buffer)
                      (not (eq buffer (current-buffer)))))
      (point . ,(and (buffer-live-p buffer)
                     (with-current-buffer buffer (point))))
      (line . ,(and (buffer-live-p buffer)
                    (with-current-buffer buffer (line-number-at-pos))))
      (column . ,(and (buffer-live-p buffer)
                      (with-current-buffer buffer (current-column))))
      (message . ,(server-record--normalize (or (current-message) "")))
      (messages . ,(vconcat (mapcar #'server-record--normalize
                                    (nreverse server-record--messages)))))))

(defun server-record--event (name state &optional extra)
  (with-temp-buffer
    (insert (json-encode `((name . ,name) (state . ,state) (extra . ,extra))) "\n")
    (append-to-file (point-min) (point-max) server-record--events))
  (setq server-record--messages nil))

(defun server-record--message (original format-string &rest args)
  (let ((text (apply original format-string args)))
    (push text server-record--messages)
    text))

(defun server-record--wait-buffer ()
  ;; The driver retargets wait-current.txt between cases.  Compare true names:
  ;; the client visits its concrete target while this process retains the
  ;; stable control symlink.
  (let ((target (file-truename server-record--wait-file)))
    (seq-find (lambda (buffer)
                (let ((file (buffer-file-name buffer)))
                  (and file (equal (file-truename file) target))))
              (buffer-list))))

(defun server-record--answer-prompt (prompt)
  (push prompt server-record--prompts)
  (eq server-record--answer 'yes))

(defun server-record--finish (name modified answer)
  (let ((buffer (server-record--wait-buffer)))
    (when buffer
      (setq server-record--answer answer server-record--prompts nil)
      (when modified (with-current-buffer buffer (goto-char (point-max)) (insert "changed\n")))
      (let ((next-buffer nil)
            (original-switch-buffer (symbol-function 'server-switch-buffer)))
        (cl-letf (((symbol-function 'yes-or-no-p) #'server-record--answer-prompt)
                  ((symbol-function 'y-or-n-p) #'server-record--answer-prompt)
                  ((symbol-function 'server-switch-buffer)
                   (lambda (&rest args)
                     (setq next-buffer (car args))
                     (apply original-switch-buffer args))))
          (with-current-buffer buffer (server-edit)))
        (server-record--event name (server-record--snapshot buffer)
                              `((next_buffer . ,(and (buffer-live-p next-buffer)
                                                     (buffer-name next-buffer)))
                                (prompts . ,(vconcat (mapcar #'server-record--normalize
                                                             (nreverse server-record--prompts))))
                                (file_contents . ,(and (file-exists-p server-record--wait-file)
                                                       (with-temp-buffer
                                                         (insert-file-contents server-record--wait-file)
                                                         (buffer-string))))))))))

(defun server-record--run-command (command)
  (pcase command
    ("open-no-wait" (server-record--event command (server-record--snapshot (get-file-buffer server-record--wait-file))))
    ("open-position" (server-record--event command (server-record--snapshot (get-file-buffer server-record--wait-file))))
    ("finish-unmodified" (server-record--finish command nil nil))
    ("finish-modified-yes" (server-record--finish command t 'yes))
    ("finish-modified-no" (server-record--finish command t 'no))
    ("previsit" (find-file-noselect server-record--wait-file) (server-record--event command (server-record--snapshot (get-file-buffer server-record--wait-file))))
    ("finish-previsited" (server-record--finish command nil nil))
    ("finish-new-buffer" (server-record--finish command nil nil))
    ("finish-two-second" (server-record--finish command nil nil))
    ("finish-first-of-two" (server-record--finish command nil nil))
    ("stop" (server-record--event command (server-record--snapshot))
             (setq server-record--done t))))

(defun server-record--poll ()
  (when (file-exists-p server-record--control)
    (let ((command (with-temp-buffer (insert-file-contents server-record--control) (string-trim (buffer-string)))))
      (unless (equal command server-record--last-command)
        (setq server-record--last-command command)
        (server-record--run-command command)))))

(advice-add 'message :around #'server-record--message)
(server-start)
(with-temp-file server-record--ready (insert "ready\n"))
(run-at-time 0 0.03 #'server-record--poll)
(run-at-time 90 nil (lambda () (setq server-record--done t)))
(while (not server-record--done) (accept-process-output nil 0.05))

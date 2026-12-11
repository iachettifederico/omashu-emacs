((:name "listing hidden omit on"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open t) :actions ((:snapshot "opened")))
 (:name "listing details shown omit on"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open t) :actions ((:keys "(" :snapshot "details")))
 (:name "listing hidden omit off"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open nil) :actions ((:snapshot "opened")))
 (:name "point and next previous movement"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open t) :actions ((:snapshot "open") (:keys "n" :snapshot "n") (:keys "p" :snapshot "p") (:keys "C-n" :snapshot "C-n") (:keys "C-p" :snapshot "C-p")))
 (:name "top and bottom remaps"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open t) :actions ((:keys "M->" :snapshot "bottom") (:keys "M-<" :snapshot "top")))
 (:name "return opens directory"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open t) :actions ((:command dired-record-goto-directory) (:keys "RET" :snapshot "directory")) :capture-selected t)
 (:name "return opens file"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open-at-file t) :actions ( (:keys "RET" :snapshot "file")) :capture-selected t)
 (:name "up goes parent"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open t) :actions ((:keys "^" :snapshot "parent")) :capture-selected t)
 (:name "alternate file replaces dired buffer"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (progn (setq capture-interactive--result (buffer-name)) (dired-record-open t))
  :actions ((:command dired-record-goto-directory) (:keys "a" :snapshot "alternate")) :capture-selected t)
 (:name "refresh rereads created file"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open t) :actions ((:command dired-record-create-refresh-file) (:keys "g" :snapshot "refreshed")))
 (:name "mark unmark and unmark all"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open-at-file t) :actions ( (:keys "m" :snapshot "marked") (:keys "u" :snapshot "unmarked") (:keys "m") (:keys "U" :snapshot "all-unmarked")))
 (:name "delete flagged confirmation and tree"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open-at-file t) :actions ( (:keys "d") (:keys "x" :snapshot "confirm") (:keys "yes RET" :snapshot "deleted") (:command dired-record-tree)))
 (:name "delete at point prompt and result"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open-at-file t) :actions ( (:keys "D" :snapshot "confirm") (:keys "yes RET" :snapshot "deleted") (:command dired-record-tree)))
 (:name "create directory prompt and result"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open t) :actions ((:keys "+" :snapshot "prompt") (:keys "made RET" :snapshot "created") (:command dired-record-tree)))
 (:name "rename prompt and listing"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open-at-file t) :actions ( (:keys "R" :snapshot "prompt") (:keys "renamed.txt RET" :snapshot "renamed") (:command dired-record-tree)))
 (:name "copy prompt and result"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open-at-file t) :actions ( (:keys "C" :snapshot "prompt") (:keys "copied.txt RET" :snapshot "copied") (:command dired-record-tree)))
 (:name "rename existing name error"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t :capture-errors t
  :recursive-edit t :start (dired-record-open-at-file t) :actions ( (:keys "R") (:keys "beta.txt RET" :snapshot "overwrite-prompt") (:keys "n" :snapshot "error")))
 (:name "create existing directory error"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t :capture-errors t
  :recursive-edit t :start (dired-record-open t) :actions ((:keys "+") (:keys "alpha-dir RET" :wait 1 :snapshot "error")))
 (:name "dired narrow keeps filter"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open t) :actions ((:keys "/") (:keys "alpha" :snapshot "filtered") (:keys "RET" :snapshot "kept")))
 (:name "dired narrow quit restores listing"
  :setup ((load (expand-file-name "dired-support.el" (file-name-directory capture-interactive--cases-file))) (dired-record-setup))
  :normalize dired-record-normalize :visible-text t :capture-buffer t
  :recursive-edit t :start (dired-record-open t) :actions ((:keys "/" :snapshot "prompt") (:keys "alpha" :snapshot "filtered") (:keys "C-g" :snapshot "restored"))))

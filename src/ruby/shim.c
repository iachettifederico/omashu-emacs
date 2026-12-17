#include <mruby.h>
#include <mruby/compile.h>
#include <mruby/string.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef int (*ruby_host_callback)(void *context, const char *name,
                                  const char *const *args, size_t argc,
                                  char **result, const char **error);

typedef struct {
  mrb_state *mrb;
  void *context;
  ruby_host_callback host_callback;
} ruby_vm;

static char *copy_string(const char *text) {
  size_t length = strlen(text);
  char *copy = malloc(length + 1);
  if (copy != NULL) {
    memcpy(copy, text, length + 1);
  }
  return copy;
}

static char *exception_string(mrb_state *mrb) {
  mrb_value exception = mrb_obj_value(mrb->exc);
  const char *class_name = mrb_obj_classname(mrb, exception);
  mrb_value message = mrb_funcall(mrb, exception, "message", 0);
  const char *message_text = mrb_str_to_cstr(mrb, mrb_obj_as_string(mrb, message));
  size_t length = strlen(class_name) + 2 + strlen(message_text) + 1;
  char *text = malloc(length);
  if (text != NULL) {
    snprintf(text, length, "%s: %s", class_name, message_text);
  }
  mrb->exc = NULL;
  return text;
}

static int finish_value(mrb_state *mrb, mrb_value value, char **result) {
  if (mrb->exc != NULL) {
    *result = exception_string(mrb);
    return 0;
  }
  *result = copy_string(mrb_str_to_cstr(mrb, mrb_inspect(mrb, value)));
  return *result != NULL;
}

static mrb_value environment_method(mrb_state *mrb, mrb_value self) {
  (void)self;
  const char *name;
  mrb_get_args(mrb, "z", &name);
  const char *value = getenv(name);
  return value == NULL ? mrb_nil_value() : mrb_str_new_cstr(mrb, value);
}

static mrb_value host_method(mrb_state *mrb, mrb_value self) {
  (void)self;
  ruby_vm *vm = mrb->ud;
  mrb_value name_value;
  mrb_value *ruby_args;
  mrb_int argc;
  const char **args;
  char *result = NULL;
  const char *error = NULL;
  mrb_int index;

  mrb_get_args(mrb, "o*", &name_value, &ruby_args, &argc);
  name_value = mrb_obj_as_string(mrb, name_value);
  args = calloc((size_t)argc, sizeof(*args));
  if (args == NULL && argc != 0) {
    mrb_raise(mrb, mrb_exc_get(mrb, "RuntimeError"), "out of memory converting host arguments");
  }
  for (index = 0; index < argc; index++) {
    ruby_args[index] = mrb_obj_as_string(mrb, ruby_args[index]);
    args[index] = mrb_str_to_cstr(mrb, ruby_args[index]);
  }

  if (vm == NULL || vm->host_callback == NULL ||
      !vm->host_callback(vm->context, mrb_str_to_cstr(mrb, name_value), args,
                         (size_t)argc, &result, &error)) {
    free(args);
    mrb_raise(mrb, mrb_exc_get(mrb, "RuntimeError"), error == NULL ? "host callback failed" : error);
  }
  free(args);
  if (result == NULL) {
    return mrb_nil_value();
  }
  mrb_value ruby_result = mrb_str_new_cstr(mrb, result);
  free(result);
  return ruby_result;
}

ruby_vm *ruby_open(void *context, ruby_host_callback host_callback) {
  ruby_vm *vm = calloc(1, sizeof(*vm));
  if (vm == NULL) {
    return NULL;
  }
  vm->mrb = mrb_open();
  if (vm->mrb == NULL) {
    free(vm);
    return NULL;
  }
  vm->context = context;
  vm->host_callback = host_callback;
  vm->mrb->ud = vm;
  struct RClass *editor = mrb_define_module(vm->mrb, "Editor");
  mrb_define_module_function(vm->mrb, editor, "__host", host_method, MRB_ARGS_ANY());
  mrb_define_module_function(vm->mrb, editor, "__env", environment_method, MRB_ARGS_REQ(1));
  return vm;
}

void ruby_close(ruby_vm *vm) {
  if (vm == NULL) {
    return;
  }
  if (vm->mrb != NULL) {
    mrb_close(vm->mrb);
  }
  free(vm);
}

int ruby_eval(ruby_vm *vm, const char *code, size_t length, const char *filename,
              char **result) {
  mrb_ccontext *context = mrb_ccontext_new(vm->mrb);
  if (context == NULL) {
    *result = copy_string("RuntimeError: could not create compiler context");
    return 0;
  }
  mrb_ccontext_filename(vm->mrb, context, filename);
  mrb_value value = mrb_load_nstring_cxt(vm->mrb, code, length, context);
  mrb_ccontext_free(vm->mrb, context);
  return finish_value(vm->mrb, value, result);
}

int ruby_call_editor(ruby_vm *vm, const char *name, char **result) {
  struct RClass *editor = mrb_module_get(vm->mrb, "Editor");
  mrb_value value = mrb_funcall(vm->mrb, mrb_obj_value(editor), "__run", 1,
                                mrb_str_new_cstr(vm->mrb, name));
  return finish_value(vm->mrb, value, result);
}

int ruby_call_editor_bridge(ruby_vm *vm, const char *name, char **result) {
  struct RClass *editor = mrb_module_get(vm->mrb, "Editor");
  mrb_value value = mrb_funcall(vm->mrb, mrb_obj_value(editor), "__run_bridge", 1,
                                mrb_str_new_cstr(vm->mrb, name));
  return finish_value(vm->mrb, value, result);
}

int ruby_resume_editor(ruby_vm *vm, const char *answer, char **result) {
  struct RClass *editor = mrb_module_get(vm->mrb, "Editor");
  mrb_value value = mrb_funcall(vm->mrb, mrb_obj_value(editor), "__resume", 1,
                                answer == NULL ? mrb_nil_value() : mrb_str_new_cstr(vm->mrb, answer));
  return finish_value(vm->mrb, value, result);
}

void ruby_full_gc(ruby_vm *vm) { mrb_full_gc(vm->mrb); }
void ruby_string_free(char *string) { free(string); }

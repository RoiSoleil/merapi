class T {
  abstract static class JobContext<C> {}

  static final class TaskData extends JobContext<TaskData> {}

  static final class Other extends JobContext<TaskData> {}

  static <A> A any() {
    return null;
  }

  static <A> A eq(A a) {
    return a;
  }

  <C extends JobContext<C>> void enqueueTask(Object d, C c, Object m) {}

  void wrong() {
    enqueueTask(any(), "text", any());
    enqueueTask(any(), eq(new Other()), any());
    enqueueTask(any(), eq(1), any());
  }
}

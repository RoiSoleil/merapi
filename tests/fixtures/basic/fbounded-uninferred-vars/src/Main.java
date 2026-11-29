public class Main {
  abstract static class JobContext<T> {}

  static final class TaskData extends JobContext<TaskData> {
    public String toString() {
      return "task";
    }
  }

  static <T> T any() {
    return null;
  }

  static <T> T eq(T t) {
    return t;
  }

  static class Detail {}

  static class Meta {}

  int calls;

  <T extends JobContext<T>> void enqueueTask(Detail d, T t, Meta m) {
    calls++;
    System.out.println("enqueue " + t);
  }

  public static void main(String[] args) {
    Main svc = new Main();
    svc.enqueueTask(any(), any(), any());
    svc.enqueueTask(eq(new Detail()), new TaskData(), any());
    svc.enqueueTask(any(), eq(new TaskData()), null);
    System.out.println(svc.calls);
  }
}

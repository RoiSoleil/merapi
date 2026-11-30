import java.util.ArrayList;
import java.util.List;

public class Main {
  interface Job<J extends Job<J, R>, R extends Run<J, R>> {}

  interface Run<J extends Job<J, R>, R extends Run<J, R>> {}

  abstract static class Mix<J extends Job<J, R> & Mix.LJ<J, R>, R extends Run<J, R> & Mix.LR<J, R>> {
    interface LJ<J extends Job<J, R> & LJ<J, R>, R extends Run<J, R> & LR<J, R>> {}

    interface LR<J extends Job<J, R> & LJ<J, R>, R extends Run<J, R> & LR<J, R>> {}

    abstract static class RunMixIn<J extends Job<J, R> & LJ<J, R>, R extends Run<J, R> & LR<J, R>> {
      protected abstract R asRun();
    }
  }

  abstract static class AP<P extends AP<P, R>, R extends AB<P, R>> implements Job<P, R>, Mix.LJ<P, R> {}

  abstract static class AB<P extends AP<P, R>, R extends AB<P, R>> implements Run<P, R>, Mix.LR<P, R> {
    @SuppressWarnings("unchecked")
    R self() {
      return (R) this;
    }

    final Mix.RunMixIn<P, R> mixIn = new Mix.RunMixIn<>() {
      @Override
      protected R asRun() {
        return self();
      }
    };
  }

  static final class Project extends AP<Project, Build> {}

  static final class Build extends AB<Project, Build> {
    public String toString() {
      return "build";
    }
  }

  static class RunList<R extends Run<?, ?>> extends ArrayList<R> {
    RunList<R> node(String n) {
      return this;
    }

    static <J extends Job<J, R>, R extends Run<J, R>> RunList<R> fromJobs(Iterable<? extends J> jobs) {
      RunList<R> out = new RunList<>();
      for (J j : jobs) {
        out.add(null);
      }
      return out;
    }
  }

  @SuppressWarnings({"unchecked", "rawtypes"})
  static RunList<?> builds(List<Object> projects) {
    return RunList.fromJobs((Iterable) projects).node("n");
  }

  public static void main(String[] args) {
    System.out.println(new Build().mixIn.asRun());
    System.out.println(builds(List.of(new Project(), new Project())).size());
  }
}

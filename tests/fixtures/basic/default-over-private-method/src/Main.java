import java.util.List;

interface Job {
    String go();
}

interface DefaultJob extends Job {
    default String go() {
        return "default";
    }
}

class Hidden {
    private String go() {
        return "private";
    }

    String callHidden() {
        return go();
    }
}

class Worker extends Hidden implements DefaultJob {
}

class Base<X> {
    public <T> T with(List<T> m) {
        return m.get(0);
    }

    public boolean with(X m) {
        return true;
    }
}

interface Phrases<Y> {
    <T> T with(List<T> m);

    boolean with(Y m);
}

class Expectations extends Base<List<Boolean>> implements Phrases<List<Boolean>> {
}

public class Main {
    public static void main(String[] args) {
        Worker w = new Worker();
        Job j = w;
        System.out.println(j.go() + " " + w.callHidden());
        Expectations e = new Expectations();
        List<Boolean> flags = List.of(false);
        boolean picked = e.with(flags);
        System.out.println(picked + " " + e.<String>with(List.of("x")));
    }
}

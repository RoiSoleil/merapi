package app;

import java.util.function.LongSupplier;
import java.util.function.Supplier;

public class Main extends lib.Base {
    private enum Local {
        A
    }

    static class Nested {
        String local(Local l) {
            return l.name();
        }
    }

    String run() {
        Mode m = mode();
        IRandom r = random();
        Writer w = writer();
        w.writeUntil(3);
        LongSupplier next = r::nextLong;
        Supplier<String> name = m::name;
        return m.name() + " " + m.equals(Mode.FAST) + " " + r.nextLong() + " " + next.getAsLong()
                + " " + name.get() + " " + new Nested().local(Local.A);
    }

    public static void main(String[] args) {
        System.out.println(new Main().run());
        System.out.println(lib.Base.entry().getValue());
    }
}

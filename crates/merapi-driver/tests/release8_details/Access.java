package release8;

public class Access {
    private static final String SEC = "sec";
    private static final int COUNT = 7;

    private Access get() {
        return this;
    }

    private int tick() {
        return 1;
    }

    class Inner {
        String annotated(Access x) {
            return (@TA String) x.SEC;
        }

        int receiver() {
            return (tick() > 0 ? get() : null).COUNT;
        }
    }
}

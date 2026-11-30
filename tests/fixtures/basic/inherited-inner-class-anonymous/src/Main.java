import java.util.ArrayList;
import java.util.List;

abstract class ProcessFunction<I, O> {
    public abstract class Context {
        public String name() {
            return "ctx";
        }
    }

    public abstract void processElement(I value, Context ctx, List<O> out);

    void run(I value, List<O> out) {
        processElement(value, new Context() {
        }, out);
    }
}

abstract class Panel<P, F> {
    protected abstract List<Creator<P, F>> createTypes();

    protected abstract class Creator<P2, F2> {
        final String label;

        Creator(String label) {
            this.label = label;
        }

        abstract String create(P2 p, F2 f);
    }

    protected abstract class CardCreator<P2, F2> extends Creator<P2, F2> {
        CardCreator(String label) {
            super(label);
        }
    }
}

class DataPanel extends Panel<String, Integer> {
    private Creator<String, Integer> some;
    private CardCreator<String, Integer> min;

    protected List<Creator<String, Integer>> createTypes() {
        List<Creator<String, Integer>> types = new ArrayList<>();
        types.add(some = new Creator<String, Integer>("some") {
            String create(String p, Integer f) {
                return label + " " + p + f;
            }
        });
        types.add(min = new CardCreator<String, Integer>("min") {
            String create(String p, Integer f) {
                return label + " " + p + f;
            }
        });
        return types;
    }
}

abstract class Context0 {
}

abstract class StressBase<C extends Context0> {
    abstract <A extends C> String printStats(A context);
}

class Stress extends StressBase<Stress.Ctx> {
    @Override
    String printStats(Ctx context) {
        return "stats";
    }

    static class Ctx extends Context0 {
    }
}

public class Main {
    public static void main(String[] args) {
        ProcessFunction<String, String> function = new ProcessFunction<>() {
            @Override
            public void processElement(String value, Context ctx, List<String> out) {
                out.add(value + " " + ctx.name());
            }
        };
        List<String> out = new ArrayList<>();
        function.run("v", out);
        System.out.println(out);
        for (Panel<String, Integer>.Creator<String, Integer> c : new DataPanel().createTypes()) {
            System.out.println(c.create("p", 1));
        }
        System.out.println(new Stress().printStats(new Stress.Ctx()));
    }
}

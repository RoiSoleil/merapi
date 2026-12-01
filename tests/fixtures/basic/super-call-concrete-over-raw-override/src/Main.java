public class Main {
    static class LogMinerEvent { String id() { return "lm"; } }
    static class DmlEvent extends LogMinerEvent { }
    static class ExtEvent extends DmlEvent { String col() { return "c"; } }

    interface SerdesProvider<T> {
        void serialize(T object, StringBuilder out);
    }

    static class LogMinerProvider<T extends LogMinerEvent> implements SerdesProvider<T> {
        @Override
        public void serialize(LogMinerEvent event, StringBuilder out) {
            out.append(event.id());
        }
    }

    static class DmlProvider<T extends DmlEvent> extends LogMinerProvider<T> {
        @Override
        public void serialize(DmlEvent event, StringBuilder out) {
            super.serialize(event, out);
            out.append("+dml");
        }
    }

    static class ExtProvider<T extends ExtEvent> extends DmlProvider<T> {
        @Override
        public void serialize(T event, StringBuilder out) {
            super.serialize(event, out);
            out.append("+").append(event.col());
        }
    }

    static abstract class AbstractProvider<T extends ExtEvent> extends DmlProvider<T> {
        void run(T event, StringBuilder out) {
            serialize(event, out);
        }
    }

    enum Kind implements SerdesProvider<String> {
        A {
            @Override
            public void serialize(String object, StringBuilder out) {
                out.append("A").append(object);
            }
        };

        void run(StringBuilder out) {
            serialize("!", out);
        }
    }

    public static void main(String[] args) {
        StringBuilder sb = new StringBuilder();
        new ExtProvider<ExtEvent>().serialize(new ExtEvent(), sb);
        new AbstractProvider<ExtEvent>() { }.run(new ExtEvent(), sb);
        Kind.A.run(sb);
        System.out.println(sb);
    }
}

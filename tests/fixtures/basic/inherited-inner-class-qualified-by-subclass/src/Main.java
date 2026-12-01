public class Main {
    static class Reducer<K, V> {
        public class Context {
            final String name;

            Context(String name) {
                this.name = name;
            }
        }

        protected String reduce(K k, Iterable<V> vs, Context c) {
            return "base";
        }

        protected String setup(Context c) {
            return "base";
        }
    }

    static class Verify extends Reducer<String, Integer> {
        @Override
        protected String reduce(String k, Iterable<Integer> vs, Verify.Context c) {
            int sum = 0;
            for (int v : vs) {
                sum += v;
            }
            return k + sum + c.name;
        }

        @Override
        protected String setup(Context c) {
            return "setup " + c.name;
        }
    }

    static class Deeper extends Verify {
        @Override
        protected String reduce(String k, Iterable<Integer> vs, Deeper.Context c) {
            return "deeper " + super.reduce(k, vs, c);
        }
    }

    public static void main(String[] args) {
        Verify v = new Verify();
        Reducer<String, Integer> r = new Deeper();
        System.out.println(v.reduce("k", java.util.List.of(1, 2), v.new Context("!")));
        System.out.println(r.reduce("k", java.util.List.of(3), r.new Context("?")));
        System.out.println(v.setup(v.new Context("s")));
    }
}

import java.util.function.Consumer;

public class Main {
    static class Builder {
        Builder with(int n, Consumer<Integer> c) {
            c.accept(n);
            return this;
        }
    }

    static String run() {
        StringBuilder out = new StringBuilder();
        int len = 1;
        String[] constants = {"c"};
        boolean flag = true;
        Consumer<Builder> outer = new Consumer<Builder>() {
            public void accept(Builder clb) {
                clb.with(1, new Consumer<Integer>() {
                        public void accept(Integer v) {
                            out.append('L');
                            out.append(len);
                        }
                    })
                   .with(2, new Consumer<Integer>() {
                        public void accept(Integer v) {
                            out.append('P');
                            out.append(constants[0]);
                        }
                    })
                   .with(3, new Consumer<Integer>() {
                        public void accept(Integer v) {
                            out.append('C');
                            out.append(flag ? 1 : 0);
                        }
                    });
                if (out.length() >= 0) {
                    clb.with(4, new Consumer<Integer>() {
                        public void accept(Integer v) {
                            out.append('D');
                            out.append(v);
                        }
                    });
                }
            }
        };
        outer.accept(new Builder());
        return out.toString();
    }

    public static void main(String[] args) {
        System.out.println(run());
    }
}

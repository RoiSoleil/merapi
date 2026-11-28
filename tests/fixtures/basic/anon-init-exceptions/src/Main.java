import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.lang.reflect.Constructor;

public class Main {
    interface Res {
        int read() throws IOException;
    }

    static class Base {
        Base(boolean fail) throws IOException, InterruptedException {
            if (fail) {
                throw new InterruptedException("base");
            }
        }
    }

    static Res open(String name) throws FileNotFoundException {
        return new Res() {
            private final RandomAccessFile f = new RandomAccessFile(name, "r");

            public int read() throws IOException {
                return f.read();
            }
        };
    }

    static Object make(Constructor<?> c) throws Exception {
        return new Object() {
            final Object o = c.newInstance();

            {
                if (o == null) {
                    throw new ClassNotFoundException("none");
                }
            }

            public String toString() {
                return "made " + o.getClass().getSimpleName();
            }
        };
    }

    static String caught(boolean fail) {
        try {
            Object o = new Object() {
                {
                    if (fail) {
                        throw new IOException("init");
                    }
                }
            };
            return "ok";
        } catch (IOException e) {
            return "caught " + e.getMessage();
        }
    }

    static String nested(String cls) {
        try {
            Object o = new Object() {
                Object inner = new Object() {
                    Class<?> k = Class.forName(cls);
                };
            };
            return "found";
        } catch (ClassNotFoundException e) {
            return "missing " + e.getMessage();
        }
    }

    static String sub(boolean fail, String cls) throws Exception {
        Base b = new Base(fail) {
            Class<?> k = Class.forName(cls);

            {
                try {
                    if (k.isInterface()) {
                        throw new java.util.concurrent.TimeoutException("caught inside");
                    }
                } catch (java.util.concurrent.TimeoutException e) {
                    k = Object.class;
                }
            }

            public String toString() {
                return k.getSimpleName();
            }
        };
        return b.toString();
    }

    public static void main(String[] args) throws Exception {
        try {
            open("/nonexistent/merapi/x");
        } catch (FileNotFoundException e) {
            System.out.println("fnf");
        }
        System.out.println(make(StringBuilder.class.getConstructor()));
        System.out.println(caught(false));
        System.out.println(caught(true));
        System.out.println(nested("java.lang.String"));
        System.out.println(nested("no.Such"));
        System.out.println(sub(false, "java.lang.Runnable"));
        try {
            sub(true, "java.lang.String");
        } catch (InterruptedException e) {
            System.out.println("interrupted " + e.getMessage());
        }
        Runnable r = () -> {
            try {
                Object o = new Object() {
                    Object c = Class.forName("java.lang.Integer");
                };
                System.out.println("lambda ok");
            } catch (ClassNotFoundException e) {
                System.out.println("lambda missing");
            }
        };
        r.run();
    }
}

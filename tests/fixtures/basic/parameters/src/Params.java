import java.lang.reflect.Constructor;
import java.lang.reflect.Executable;
import java.lang.reflect.Method;
import java.lang.reflect.Parameter;
import java.util.Arrays;
import java.util.Comparator;

public class Params implements Comparable<Params> {
    public int compareTo(Params other) {
        return 0;
    }

    void plain(final int first, String second, long... rest) {
    }

    static <T> T generic(T value) {
        return value;
    }

    class Inner {
        Inner(final int v) {
        }
    }

    private class Priv {
        Priv(final int v) {
        }
    }

    Object makeInnerAnon(final String message) {
        return new Inner(2) {
            String get() {
                return message;
            }
        };
    }

    Object makeLocalAnon(final String message) {
        class LocalBase {
            LocalBase(final int v) {
            }
        }
        return new LocalBase(2) {
            String get() {
                return message;
            }
        };
    }

    enum Color {
        RED, GREEN;

        Color() {
        }
    }

    record Point(int x, String y) {
    }

    static void show(Class<?> c) {
        Executable[] all = new Executable[c.getDeclaredMethods().length + c.getDeclaredConstructors().length];
        int i = 0;
        for (Method m : c.getDeclaredMethods()) {
            all[i++] = m;
        }
        for (Constructor<?> k : c.getDeclaredConstructors()) {
            all[i++] = k;
        }
        Arrays.sort(all, Comparator.comparing(Executable::toGenericString));
        for (Executable e : all) {
            if (e.getName().startsWith("lambda$")) {
                continue;
            }
            StringBuilder sb = new StringBuilder(e.toGenericString()).append(" ->");
            for (Parameter p : e.getParameters()) {
                sb.append(' ').append(p.getName());
                if (p.isImplicit()) {
                    sb.append("[implicit]");
                }
                if (p.isSynthetic()) {
                    sb.append("[synthetic]");
                }
                if (java.lang.reflect.Modifier.isFinal(p.getModifiers())) {
                    sb.append("[final]");
                }
            }
            System.out.println(sb);
        }
    }

    public static void main(String[] args) {
        int captured = args.length;
        class Local {
            int get(int extra) {
                return captured + extra;
            }
        }
        Object anon = new Object() {
            int twice(int z) {
                return 2 * z + captured;
            }
        };
        show(Params.class);
        show(Inner.class);
        show(Priv.class);
        show(new Params().makeInnerAnon("x").getClass());
        show(new Params().makeLocalAnon("x").getClass());
        show(Color.class);
        show(Point.class);
        show(Local.class);
        show(anon.getClass());
    }
}

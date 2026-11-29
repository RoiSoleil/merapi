import java.util.ArrayList;
import java.util.Dictionary;
import java.util.Hashtable;
import java.util.List;
import java.util.Optional;

interface Crud<T, ID> {
    <S extends T> S save(S s);

    <S extends T> Iterable<S> saveAll(Iterable<S> it);

    Optional<T> find(ID id);
}

interface Repo extends Crud<String, Long> {
    void dummy();
}

class RepoImpl implements Repo {
    @Override
    public void dummy() {
    }

    @Override
    public <S extends String> S save(S s) {
        return s;
    }

    @Override
    public <S extends String> Iterable<S> saveAll(Iterable<S> it) {
        return it;
    }

    @Override
    public Optional<String> find(Long id) {
        return Optional.of("id" + id);
    }
}

interface Factory<E extends Throwable> {
    <T extends E> List<T> create(T t);
}

interface Registry {
    <S> List<S> register(Class<S> type, Factory<? extends RuntimeException> factory, Dictionary<String, ?> props);

    <S> List<S> register(Class<S> type, S service, Dictionary<String, ?> props);
}

class TextIn {
    <A extends Appendable & CharSequence> CharSequence textTo(A a) {
        return a;
    }
}

class CsvIn extends TextIn {
    @Override
    <T extends Appendable & CharSequence> T textTo(T a) {
        return a;
    }
}

class Wire {
    class ValueIn {
        <A extends Appendable & CharSequence> CharSequence read(A a) {
            return a;
        }
    }
}

class CsvWire extends Wire {
    class CsvValueIn extends ValueIn {
        @Override
        <T extends Appendable & CharSequence> T read(T a) {
            return a;
        }
    }
}

interface Phrases<Y> {
    <T> T with(List<T> m);

    boolean with(Y m);
}

class Base<X> {
    public <T> T with(List<T> m) {
        return m.get(0);
    }

    public boolean with(X m) {
        return true;
    }
}

class Expectations extends Base<List<Boolean>> implements Phrases<List<Boolean>> {
}

public class Main {
    static <X extends Throwable> String add(Class<X> type, Factory<X> factory) {
        return type.getSimpleName() + factory.create(null).size();
    }

    public static void main(String[] args) {
        RepoImpl repo = new RepoImpl();
        System.out.println(repo.save("a") + repo.find(1L).get());
        Crud<String, Long> crud = repo;
        System.out.println(crud.save("b") + crud.saveAll(List.of("c")).iterator().next());
        System.out.println(add(IllegalStateException.class, new Factory<IllegalStateException>() {
            public <T extends IllegalStateException> List<T> create(T t) {
                return new ArrayList<>();
            }
        }));
        Registry registry = new Registry() {
            @Override
            public <S> List<S> register(Class<S> type, Factory<? extends RuntimeException> factory,
                    Dictionary<String, ?> props) {
                return new ArrayList<>();
            }

            @Override
            public <S> List<S> register(Class<S> type, S service, Dictionary<String, ?> props) {
                List<S> out = new ArrayList<>();
                out.add(service);
                return out;
            }
        };
        System.out.println(registry.register(String.class, "svc", new Hashtable<String, Object>()));
        TextIn in = new CsvIn();
        System.out.println(in.textTo(new StringBuilder("csv")));
        CsvWire wire = new CsvWire();
        Wire.ValueIn vin = wire.new CsvValueIn();
        System.out.println(vin.read(new StringBuilder("wire")));
        Expectations e = new Expectations() {
        };
        Phrases<List<Boolean>> p = e;
        System.out.println(e.<String>with(List.of("x")) + " " + p.with(List.of(true)));
        List<Boolean> flags = List.of(false);
        boolean picked = e.with(flags);
        System.out.println(picked + " " + p.with(flags));
    }
}

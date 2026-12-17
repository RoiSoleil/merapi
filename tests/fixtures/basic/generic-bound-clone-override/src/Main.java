interface Query<Q> {}

abstract class ProjectableSQLQuery<T, Q extends ProjectableSQLQuery<T, Q> & Query<Q>> {
    protected void clone(Q query) {}

    public abstract Q clone();
}

class UnionImpl<T, Q extends ProjectableSQLQuery<T, Q> & Query<Q>> {
    private final Q query;

    UnionImpl(Q query) {
        this.query = query;
    }

    Q copy() {
        return query.clone();
    }
}

public class Main {
    static class ConcreteQuery extends ProjectableSQLQuery<Integer, ConcreteQuery> implements Query<ConcreteQuery> {
        @Override
        public ConcreteQuery clone() {
            return this;
        }
    }

    public static void main(String[] args) {
        System.out.println(new UnionImpl<>(new ConcreteQuery()).copy() != null);
    }
}

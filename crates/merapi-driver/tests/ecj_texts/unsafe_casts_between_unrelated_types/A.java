interface Watch<T> { }

interface Filter<T, L, R> extends Watch<T> { }

interface Resource<T> extends Watch<T> { }

class A<T> {
    Filter<String, A<String>, Resource<String>> filter;

    void m(Resource<String> r) { filter = (Filter<String, A<String>, Resource<String>>) r; }

    <Q> Filter<Q, A<Q>, Resource<Q>> n(Resource<Q> r) { return (Filter<Q, A<Q>, Resource<Q>>) r; }

    Filter<?, ?, ?> o(Resource<String> r) { return (Filter<?, ?, ?>) r; }

    Filter<String, A<String>, Resource<String>>[] p(Resource<String>[] r) { return (Filter<String, A<String>, Resource<String>>[]) r; }
}

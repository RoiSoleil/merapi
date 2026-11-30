import java.util.ArrayList;
import java.util.List;

public class Main {
    interface Extension {}

    interface ExtensionFactory<T extends Extension> {
        T create();
    }

    static class FlowBase<V, E> {
        V label;
        List<Extension> created = new ArrayList<>();

        public class VertexBase implements Extension {
            V owner() {
                return label;
            }
        }

        public class FlowEdge implements Extension {}

        protected <VE extends VertexBase> void init(V source, ExtensionFactory<VE> vertices, ExtensionFactory<FlowEdge> edges) {
            label = source;
            created.add(vertices.create());
            created.add(edges.create());
        }

        VertexBase first() {
            return (VertexBase) created.get(0);
        }
    }

    static class Impl<V, E> extends FlowBase<V, E> {
        private final ExtensionFactory<Vertex> vertexFactory;
        private final ExtensionFactory<FlowEdge> edgeFactory;
        List<FlowEdge> edges = new ArrayList<>();

        Impl() {
            vertexFactory = Vertex::new;
            edgeFactory = FlowEdge::new;
        }

        String run(V source) {
            super.init(source, vertexFactory, edgeFactory);
            Vertex v = (Vertex) first();
            return v.owner() + " " + v.mark + " " + created.size();
        }

        private class Vertex extends VertexBase {
            String mark = "vertex";
        }
    }

    public static void main(String[] args) throws Exception {
        System.out.println(new Impl<String, Integer>().run("source"));
        System.out.println(Impl.class.getDeclaredField("edgeFactory").getGenericType());
        System.out.println(Impl.class.getDeclaredField("edges").getGenericType());
    }
}

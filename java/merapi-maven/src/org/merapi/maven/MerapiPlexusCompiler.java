package org.merapi.maven;

import java.util.Arrays;
import java.util.List;
import javax.inject.Named;
import javax.inject.Singleton;
import javax.tools.JavaCompiler;
import org.codehaus.plexus.compiler.javac.InProcessCompiler;
import org.codehaus.plexus.compiler.javac.JavacCompiler;
import org.codehaus.plexus.compiler.javac.JavaxToolsCompiler;

@Named("merapi")
@Singleton
public class MerapiPlexusCompiler extends JavacCompiler {
    private final InProcessCompiler merapi = (args, config, sourceFiles) -> {
        JavaCompiler compiler = compiler(Arrays.asList(sourceFiles));
        return new JavaxToolsCompiler() {
            @Override
            protected JavaCompiler newJavaCompiler() {
                return compiler;
            }
        }.compileInProcess(args, config, new String[0]);
    };

    private static JavaCompiler compiler(List<String> sources) {
        try {
            return (JavaCompiler) Class.forName("org.merapi.api.MerapiCompiler", true,
                    MerapiPlexusCompiler.class.getClassLoader()).getConstructor(List.class).newInstance(sources);
        } catch (ReflectiveOperationException | LinkageError e) {
            throw new IllegalStateException("Merapi needs Maven to run on Java 21 or later", e);
        }
    }

    @Override
    public String getCompilerId() {
        return "merapi";
    }

    @Override
    protected InProcessCompiler inProcessCompiler() {
        return merapi;
    }
}

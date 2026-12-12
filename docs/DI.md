# DI — Especificação do Programa DisTorrent

> Prompt recebido em 2026-12-12. Preservado integralmente para leitura obrigatória
> antes de qualquer bloco do programa DI. A versão de referência citada é `1.1.83`,
> mas o código e a última release verificados estão em `1.1.82-pre-alpha`.
> Este arquivo só deve ser removido quando todo o programa estiver concluído e o
> dono confirmar a remoção (pedido original: "salva esse objetivo num md e quando
> terminar apaga o md").

# DI

O objetivo é transformar o DisTorrent em uma plataforma de comunicação descentralizada, segura, resiliente, eficiente e independente de infraestrutura centralizada obrigatória.

Este projeto deve evoluir a partir da implementação real existente, sem descartar funcionalidades que já funcionam.

**Repositório oficial:**
https://github.com/ArthurFreire77/dis-torrent

**Versão de referência informada pelo desenvolvedor:** 1.1.83.

A versão encontrada no código, nos arquivos de configuração e no sistema de releases deve ser verificada antes de qualquer alteração.

Não presuma que o repositório está atualizado apenas porque esta especificação informa a versão 1.1.83.

---

# PARTE 1 — ORQUESTRAÇÃO DOS MODELOS E SUBAGENTES

## 1.1. Hierarquia dos agentes

Utilize o Kimi K3.1 Pro como modelo principal, caso esteja disponível na configuração do OpenCode.

O agente principal deve ser responsável por:

- Compreender toda a arquitetura.
- Manter uma visão global do projeto.
- Definir prioridades.
- Dividir tarefas.
- Delegar implementação.
- Revisar resultados.
- Resolver conflitos.
- Integrar alterações.
- Validar segurança.
- Executar testes finais.
- Garantir compatibilidade entre módulos.

Utilize agentes DeepSeek como executores especializados.

Não deixe o agente principal gastar todo o contexto implementando tarefas pequenas que podem ser delegadas.

## 1.2. Equipes de subagentes DeepSeek

Crie ou utilize agentes especializados, conforme as capacidades reais do OpenCode.

**DEEPSEEK-01 — NETWORK ENGINEER**

Responsabilidades:
- Arquitetura P2P.
- Descoberta de peers.
- DHT.
- STUN.
- NAT traversal.
- Conexões diretas.
- Relays.
- Descoberta em LAN.
- Recuperação de conexões.
- Sincronização de rede.
- Redução de dependências centralizadas.

**DEEPSEEK-02 — STORAGE ENGINEER**

Responsabilidades:
- Armazenamento distribuído.
- Replicação.
- Fragmentação de dados.
- Distribuição de blocos.
- Quotas.
- Retenção.
- Evicção inteligente.
- Recuperação de dados.
- Integração com StormVault.

**DEEPSEEK-03 — SECURITY ENGINEER**

Responsabilidades:
- Criptografia.
- Autenticação.
- Gerenciamento de chaves.
- Proteção de identidade.
- Validação de peers.
- Proteção contra dados maliciosos.
- Segurança dos aplicativos.
- Auditoria de permissões.
- Proteção contra abuso.

**DEEPSEEK-04 — FRONTEND ENGINEER**

Responsabilidades:
- Interface.
- Experiência do usuário.
- Mapa da rede.
- Histórico de atividades.
- Community Memory.
- Indicadores de sincronização.
- Configurações.
- Interface de chamadas.
- Tradução para português brasileiro.

**DEEPSEEK-05 — APPLICATION ENGINEER**

Responsabilidades:
- Ecossistema de aplicativos P2P.
- APIs internas.
- Aplicativos colaborativos.
- Bots.
- Jogos.
- Enquetes.
- Calendários.
- Documentos.
- Ferramentas para comunidades.

**DEEPSEEK-06 — CALLS ENGINEER**

Responsabilidades:
- Chamadas P2P.
- Comunicação de áudio e vídeo.
- Mesh.
- SFU.
- Relays.
- Sincronização de objetos colaborativos.
- Otimização de latência e largura de banda.

**DEEPSEEK-07 — PLATFORM ENGINEER**

Responsabilidades:
- Linux.
- Android.
- Windows.
- Builds.
- Atualizações.
- Instaladores.
- Scripts de implantação.
- CI/CD.
- Recuperação de falhas.

**DEEPSEEK-08 — QA ENGINEER**

Responsabilidades:
- Testes unitários.
- Testes de integração.
- Testes de rede.
- Testes de sincronização.
- Testes de armazenamento.
- Testes de segurança.
- Testes de regressão.
- Validação de desempenho.

## 1.3. Como os agentes devem trabalhar

Cada tarefa delegada deve possuir:

1. Identificador.
2. Objetivo.
3. Contexto técnico.
4. Arquivos que devem ser inspecionados.
5. Arquivos que podem ser modificados.
6. Dependências.
7. Restrições.
8. Resultado esperado.
9. Critérios de aceitação.
10. Testes obrigatórios.

Os agentes devem receber instruções específicas, não pedidos genéricos como "melhore a rede".

O agente principal deve dividir o trabalho em tarefas independentes sempre que possível.

### Paralelismo

Execute em paralelo:
- Análise de módulos independentes.
- Testes de componentes diferentes.
- Revisões de segurança.
- Documentação técnica.
- Implementações que não compartilhem os mesmos arquivos.

Não permita que vários agentes alterem simultaneamente os mesmos arquivos sem coordenação.

Se duas tarefas dependerem uma da outra, respeite a ordem de dependência.

### Uso dos modelos

- Kimi K3.1 Pro: arquitetura, planejamento, decisões difíceis e integração.
- DeepSeek: implementação prática, correções, testes e tarefas especializadas.
- Modelos adicionais: somente quando houver uma vantagem técnica clara.

Primeiro inspecione os agentes, provedores e modelos configurados no OpenCode.

Não invente nomes de modelos, IDs de provedores ou configurações.

Se o DeepSeek não estiver disponível, identifique exatamente o problema e informe como configurar o modelo. Continue com os recursos disponíveis sem fingir que utilizou agentes.

Não crie subagentes sem necessidade. Prefira uma equipe pequena e produtiva.

---

# PARTE 2 — INSPEÇÃO COMPLETA DO PROJETO

## 2.1. Auditoria inicial

Antes de modificar qualquer código, faça uma análise real do repositório.

Inspecione:

- Estrutura de diretórios.
- Linguagens utilizadas.
- Frameworks.
- Dependências.
- Sistemas de build.
- Banco de dados.
- Camada de persistência.
- Protocolos de comunicação.
- Sistema de identidade.
- Sistema de autenticação.
- Criptografia.
- Mensagens.
- Servidores.
- Grupos.
- Chamadas.
- Armazenamento.
- StormVault.
- P2P.
- DHT.
- STUN.
- NAT traversal.
- Relays.
- MQTT.
- Atualizações.
- Aplicativos.
- Bots.
- Interface.
- Configurações.
- Sistema de permissões.

Identifique o que realmente existe no código.

Não conclua que uma funcionalidade está implementada apenas porque aparece na documentação ou na interface.

## 2.2. Classificação das funcionalidades

Crie uma matriz de auditoria:

| Estado | Significado |
|---|---|
| Completa | Implementada e testada |
| Parcial | Existe, mas faltam partes |
| Defeituosa | Existe, mas apresenta problemas |
| Ausente | Não existe |
| Não validada | Não foi possível confirmar |

Para cada funcionalidade, registre:
- Arquivos envolvidos.
- Dependências.
- Problemas encontrados.
- Testes existentes.
- Melhorias necessárias.

## 2.3. Preservação da arquitetura

Não faça reescrita completa.

Não substitua um sistema funcional por outro apenas por preferência tecnológica.

Antes de adicionar uma dependência, verifique se o projeto já possui uma solução equivalente.

Mantenha compatibilidade com dados antigos e versões anteriores sempre que possível.

---

# PARTE 3 — FILOSOFIA E MODELO DO PRODUTO

O DisTorrent deve continuar sendo uma plataforma de comunicação.

Preserve os conceitos conhecidos:

- Servidores.
- Canais.
- Grupos.
- Conversas privadas.
- Mensagens.
- Chamadas.
- Usuários.
- Bots.
- Aplicativos.

Não substitua servidores, grupos e chamadas por uma estrutura obrigatória chamada Núcleos.

A arquitetura interna pode utilizar estruturas adicionais, mas a experiência principal deve continuar familiar.

### Princípios fundamentais

1. Descentralização.
2. Ausência de dependência obrigatória de serviços pagos.
3. Privacidade.
4. Segurança.
5. Controle do usuário.
6. Baixo consumo de recursos.
7. Funcionamento em diferentes sistemas operacionais.
8. Compatibilidade.
9. Recuperação automática.
10. Transparência sobre o estado real da rede.

O DisTorrent deve funcionar sem depender de um único servidor central para manter sua operação.

---

# PARTE 4 — IDENTIDADE E MIGRAÇÃO DE DISPOSITIVOS

## 4.1. Identidade distribuída

Inspecione o sistema de identidade existente.

Melhore:
- Autenticação.
- Identificação de dispositivos.
- Gerenciamento de chaves.
- Sessões.
- Revogação.
- Recuperação de contas.
- Proteção contra falsificação de identidade.

Não crie um provedor central obrigatório de identidade.

Utilize mecanismos criptográficos consolidados e bibliotecas auditadas.

## 4.2. Migração entre dispositivos

Crie um processo simples de migração.

Fluxo esperado:

1. Usuário instala o DisTorrent no novo dispositivo.
2. O aplicativo apresenta uma opção de vinculação.
3. O dispositivo antigo autoriza o novo.
4. O pareamento ocorre por QR Code ou mecanismo seguro equivalente.
5. É estabelecido um canal criptografado.
6. Os dispositivos negociam quais dados já existem.
7. Somente os dados ausentes são transferidos.
8. O novo dispositivo valida os dados recebidos.
9. A sincronização continua em segundo plano conforme os limites configurados.

Não obrigue o usuário a copiar todos os dados novamente.

Permita múltiplos dispositivos simultâneos.

## 4.3. Segurança da migração

Implemente:
- Autorização explícita.
- Proteção contra replay.
- Verificação de identidade.
- Expiração de solicitações.
- Revogação de dispositivos.
- Recuperação de transferências interrompidas.
- Proteção das chaves privadas.
- Registro das operações importantes.

Não transmita chaves privadas em texto aberto.

---

# PARTE 5 — TRANSFERÊNCIA DE PROPRIEDADE DE SERVIDORES

A propriedade de um servidor deve poder ser transferida para outra conta.

Não confunda essa operação com a migração de dispositivos.

## 5.1. Fluxo de transferência

1. O proprietário atual seleciona o novo proprietário.
2. O sistema envia uma solicitação.
3. O destinatário aceita.
4. O proprietário atual autoriza a transferência final.
5. O sistema valida as assinaturas e permissões.
6. O estado da propriedade é atualizado.
7. A atualização é propagada aos participantes.

A transferência exige autorização do proprietário atual.

## 5.2. Dados preservados

A transferência deve preservar:

- Identificação do servidor.
- Canais.
- Mensagens.
- Histórico.
- Cargos.
- Permissões.
- Configurações.
- Bots.
- Aplicativos.
- Arquivos.
- Referências.
- Dados necessários para sincronização.

## 5.3. Consistência

Implemente proteção contra:

- Dois proprietários simultâneos.
- Transferências repetidas.
- Solicitações antigas.
- Alterações concorrentes.
- Perda de dados.
- Transferências interrompidas.
- Estado inconsistente entre peers.

A operação deve ser verificável e recuperável.

O antigo proprietário continua como membro e mantém apenas as permissões que lhe forem atribuídas.

---

# PARTE 6 — STORMVAULT E BACKUP

Preserve o StormVault como mecanismo de backup e restauração.

Não o substitua pelo sistema de armazenamento distribuído.

Investigue sua implementação e melhore:

- Integridade dos backups.
- Verificação de conteúdo.
- Restauração.
- Compatibilidade de versões.
- Recuperação após falhas.
- Proteção de dados.
- Transferência incremental quando possível.

Backups devem permitir recuperação confiável mesmo quando parte da rede estiver indisponível.

Não declare que um backup está íntegro sem verificar seus dados.

---

# PARTE 7 — ARMAZENAMENTO DISTRIBUÍDO

Esta é uma das partes centrais da evolução do DisTorrent.

## 7.1. Contribuição de armazenamento

Implemente contribuição de armazenamento configurável entre 1 GB e 10 GB.

A configuração deve ser realizada durante a instalação ou onboarding, com possibilidade de alteração posterior dentro das regras do sistema.

Exemplo:

Um usuário configura 1 GB e participa de quatro servidores.

A capacidade planejada pode ser dividida em:
- Servidor A: 250 MB.
- Servidor B: 250 MB.
- Servidor C: 250 MB.
- Servidor D: 250 MB.

Essa divisão deve considerar disponibilidade real de espaço, quotas e necessidades de cada servidor.

Permita também configuração de limites específicos por servidor.

## 7.2. Storage Guard

Crie um controlador de recursos chamado Storage Guard.

Ele deve controlar:

- Capacidade global.
- Capacidade por dispositivo.
- Capacidade por servidor.
- Capacidade por usuário.
- Espaço livre.
- Espaço reservado.
- Espaço ocupado.
- Taxa de utilização.
- Operações simultâneas.
- Limites de transferência.

Proteja os participantes contra abuso.

Exemplo de abuso que deve ser evitado:

Um usuário envia uma quantidade enorme de conteúdo e tenta ocupar todo o armazenamento dos demais participantes.

O sistema deve aplicar quotas e impedir que um usuário ultrapasse os limites autorizados.

## 7.3. Regras de download

Regras obrigatórias:

- Não baixar fotos automaticamente.
- Não baixar vídeos automaticamente.
- Não baixar áudios automaticamente.
- Não baixar arquivos automaticamente.
- Não baixar mídias para replicação sem autorização.
- Não obrigar o usuário a semear arquivos que baixou.
- Não reduzir a qualidade original de arquivos.
- Não transcodificar mídias automaticamente.

O download deve acontecer somente quando o usuário solicitar explicitamente.

O compartilhamento posterior deve respeitar as configurações de participação, as quotas e o consentimento.

## 7.4. Preservação da qualidade

Mantenha o conteúdo original.

É permitido:
- Dividir dados em blocos.
- Calcular hashes.
- Criptografar.
- Distribuir fragmentos.
- Reunir os fragmentos na restauração.

Não é permitido alterar silenciosamente o conteúdo original.

O arquivo restaurado deve ser idêntico ao original, validado por hash.

## 7.5. Criptografia das réplicas

Todas as réplicas devem ser protegidas.

Requisitos:

- Criptografia em trânsito.
- Criptografia em repouso.
- Controle de acesso.
- Separação de chaves por contexto apropriado.
- Proteção contra peers não autorizados.
- Verificação de integridade.
- Rotação e revogação de chaves quando necessário.

Um peer que armazena uma réplica não deve receber automaticamente a capacidade de ler o conteúdo.

Use bibliotecas consolidadas e não invente algoritmos criptográficos.

## 7.6. Retenção

Utilize 30 dias como período padrão configurável.

Permita políticas diferentes por servidor e categorias de dados, respeitando a proteção contra exclusão da última cópia conhecida.

A retenção não deve ser confundida com a obrigação de manter dados em todos os dispositivos.

## 7.7. Intelligent Message Rotation — IMR

Desenvolva um algoritmo de gerenciamento inteligente de mensagens.

Quando o armazenamento estiver cheio e uma nova réplica de mensagem precisar ser recebida:

1. Identifique candidatos antigos.
2. Consulte a idade de cada mensagem.
3. Consulte a quantidade de réplicas verificadas.
4. Considere a disponibilidade das réplicas.
5. Considere a importância e as regras de preservação.
6. Priorize mensagens antigas que possuem muitas cópias válidas.
7. Preserve mensagens recentes.
8. Proteja a última cópia conhecida.
9. Remova apenas a cópia local quando houver alternativas seguras.

Exemplo ilustrativo:

| Idade | Réplicas válidas | Prioridade de evicção |
|---|---:|---|
| 45 dias | 8 | Alta |
| 30 dias | 5 | Alta |
| 12 dias | 3 | Média |
| 5 dias | 2 | Baixa |
| 1 dia | 1 | Protegida |

Esses valores são exemplos. Implemente uma pontuação configurável e baseada em disponibilidade real, não apenas na quantidade nominal de réplicas.

### Regra da última cópia

Nunca remova automaticamente a última cópia conhecida de um conteúdo protegido.

Se não houver candidato seguro:
- Interrompa a aceitação de novas réplicas.
- Informe a falta de espaço.
- Não viole a proteção da última cópia.

A rede não pode prometer disponibilidade quando todos os dispositivos que possuem o conteúdo estiverem offline.

## 7.8. Recuperação de mensagens antigas

Quando um usuário abrir uma conversa antiga:

1. Identifique mensagens ausentes localmente.
2. Consulte os peers disponíveis.
3. Localize cópias verificadas.
4. Solicite os blocos ausentes.
5. Retome transferências interrompidas.
6. Verifique hashes.
7. Reconstrua o conteúdo.
8. Atualize o estado local.

Não apresente mensagens como disponíveis quando não foi possível recuperá-las.

---

# PARTE 8 — REPLICA INTELLIGENCE

Implemente inteligência para distribuição de réplicas.

O objetivo é reduzir o risco de perda de disponibilidade.

O sistema deve identificar:
- Conteúdos com poucas cópias.
- Peers que armazenam os conteúdos.
- Disponibilidade observada.
- Espaço disponível.
- Distribuição entre dispositivos.
- Falhas recorrentes.
- Réplicas corrompidas.

Priorize conteúdos vulneráveis dentro das quotas.

Não faça download automático de mídias ou arquivos.

Não crie replicações infinitas.

Não ultrapasse os limites definidos pelo usuário.

---

# PARTE 9 — REDE P2P E DESCENTRALIZAÇÃO

## 9.1. Arquitetura

Investigue e melhore os mecanismos existentes de:

- P2P.
- DHT.
- STUN.
- NAT traversal.
- UDP.
- TCP.
- Descoberta local.
- Relays.
- Bootstrap.
- Sincronização.
- MQTT, se utilizado.
- Conectividade entre redes.

Não presuma que todos esses mecanismos já estejam implementados.

## 9.2. Eliminação de pontos únicos de falha

O DisTorrent não deve depender obrigatoriamente de um único:

- Servidor de bootstrap.
- Broker MQTT.
- Servidor STUN.
- Relay.
- Tracker.
- Provedor de identidade.
- Serviço de descoberta.

Implemente alternativas comunitárias e configuráveis.

Permita múltiplos pontos de entrada e recuperação de conexão.

## 9.3. Adaptive Delivery

Crie um sistema de seleção de rotas.

Ele deve avaliar:
- Latência.
- Estabilidade.
- Disponibilidade.
- Perda de pacotes.
- Largura de banda.
- Consumo de recursos.
- Privacidade.

Escolha entre:
- P2P direto.
- Outro peer disponível.
- Relay comunitário.
- Caminhos alternativos suportados.

Não escolha uma rota apenas pela menor latência se isso comprometer segurança ou privacidade.

## 9.4. Self-Healing Network

Implemente recuperação automática.

Quando um peer ficar indisponível:
1. Detecte a falha.
2. Verifique se existem outros peers.
3. Procure caminhos alternativos.
4. Retome sincronização.
5. Recupere dados ausentes quando possível.
6. Atualize o estado da rede.

Evite ciclos infinitos de reconexão.

## 9.5. Local Community Mode

Permita que dispositivos conectados à mesma rede local continuem se comunicando quando a internet estiver indisponível.

Quando a conexão voltar:
- Reconcilie eventos.
- Sincronize alterações.
- Resolva conflitos.
- Preserve a integridade.
- Evite duplicações.

---

# PARTE 10 — NETWORK MAP

Desenvolva um mapa visual da rede.

O objetivo é tornar a infraestrutura descentralizada compreensível.

Exiba:
- Nós conectados.
- Estado dos nós.
- Conexões diretas.
- Conexões por relay.
- Quantidade de réplicas.
- Estado de sincronização.
- Saúde da rede.
- Conectividade local ou externa.

## Privacidade do mapa

Não mostre:
- Endereços IP.
- Endereços de conexão.
- Chaves privadas.
- Dados pessoais.
- Identificadores estáveis que permitam rastreamento desnecessário.

Fingerprints criptográficos são identificadores derivados de chaves e podem permitir correlacionar uma identidade entre diferentes sessões.

Não exponha fingerprints de identidade no mapa público.

Quando forem necessários para operações técnicas ou diagnóstico, mantenha-os em áreas apropriadas, com controle de acesso e autorização.

Use identificadores visuais temporários para os nós.

Esses identificadores não devem permitir acompanhar permanentemente o mesmo usuário entre sessões.

---

# PARTE 11 — DATA INTEGRITY GUARDIAN

Crie um sistema responsável por verificar a integridade de dados.

Funções:

- Verificação de hashes.
- Verificação de blocos.
- Detecção de corrupção.
- Validação de eventos assinados.
- Identificação de réplicas inválidas.
- Recuperação de dados.
- Registro de falhas.
- Verificação após transferência.
- Verificação após restauração.

Um peer conhecido não deve ser considerado automaticamente confiável.

Os dados precisam ser validados independentemente da origem.

Se um bloco estiver corrompido:
1. Identifique o problema.
2. Isole o bloco inválido.
3. Procure outra réplica.
4. Recupere o conteúdo.
5. Verifique novamente.
6. Registre o evento.

---

# PARTE 12 — ADAPTIVE RESOURCE MANAGER

Crie um gerenciador de recursos do dispositivo.

Ele deve observar:

- CPU.
- RAM.
- Armazenamento.
- Bateria.
- Rede.
- Largura de banda.
- Estado da conexão.
- Quantidade de operações simultâneas.

Adapte automaticamente:
- Frequência de sincronização.
- Número de transferências simultâneas.
- Operações de replicação.
- Tarefas de verificação.
- Descoberta de peers.
- Atividades em segundo plano.

Permita configurar limites manualmente.

Quando o dispositivo estiver sobrecarregado, reduza as tarefas de fundo sem comprometer a consistência dos dados.

---

# PARTE 13 — COMMUNITY MEMORY

Melhore o sistema de organização de informações das comunidades.

Permita salvar explicitamente:
- Decisões.
- Regras.
- Tutoriais.
- Documentos.
- Projetos.
- Informações importantes.
- Referências.

Implemente:
- Pesquisa.
- Organização.
- Categorias.
- Ligações entre conteúdos.
- Controle de permissões.
- Histórico de alterações.
- Sincronização distribuída.

Não crie projetos, documentos ou tarefas automaticamente com base em mensagens comuns.

Toda criação deve partir de uma ação explícita do usuário.

---

# PARTE 14 — UNIVERSAL ACTIVITY STREAM

Adicione um pequeno ícone de histórico em um canto da interface.

Ao clicar, o usuário acessa uma linha do tempo das atividades do servidor.

Exemplos:
- Entrada e saída de membros.
- Alterações de cargos.
- Alterações de permissões.
- Criação de canais.
- Alterações de configurações.
- Eventos de moderação.
- Instalação de aplicativos.
- Transferência de propriedade.

Implemente:
- Filtros.
- Pesquisa.
- Paginação.
- Datas.
- Categorias.
- Controle de acesso.
- Histórico verificável.

Não exiba eventos privados para usuários sem permissão.

Não transforme o histórico em um mecanismo de vigilância de usuários.

---

# PARTE 15 — PRESENCE ENGINE

Melhore a presença distribuída.

Estados:
- Online.
- Ausente.
- Ocupado.
- Offline.

Implemente:
- Expiração de presença.
- Sincronização entre dispositivos.
- Controle de visibilidade.
- Privacidade.
- Recuperação após desconexões.
- Detecção de sessões antigas.

Não apresente uma presença como atual quando os dados estiverem desatualizados.

A interface deve distinguir presença confirmada de presença estimada.

---

# PARTE 16 — ECOSSISTEMA DE APLICATIVOS P2P

Desenvolva uma plataforma para aplicativos que desenvolvedores criam que funcionem dentro do DisTorrent, de maneira segura.

Exemplos:

- Jogos.
- Documentos colaborativos.
- Kanban.
- Enquetes.
- Calendários.
- Votações.
- Bots de moderação.
- Ferramentas administrativas.
- Ferramentas de comunidade.
- Aplicativos de produtividade.

## 16.1. API de aplicativos

Crie APIs internas para:
- Identidade.
- Usuários.
- Servidores.
- Canais.
- Permissões.
- Armazenamento.
- Sincronização.
- Comunicação.
- Eventos.
- Interface.

As APIs devem ter versões e contratos documentados.

## 16.2. Sandbox

Cada aplicativo deve funcionar em ambiente isolado.

Implemente:
- Permissões explícitas.
- Controle de CPU.
- Controle de memória.
- Limite de armazenamento.
- Controle de rede.
- Acesso limitado a arquivos.
- Acesso limitado a conversas.
- Revogação de permissões.

Um aplicativo não deve acessar dados privados apenas por estar instalado em um servidor.

O usuário deve saber quais permissões está concedendo.

## 16.3. Distribuição

Investigue formas de distribuir aplicativos entre peers.

A distribuição deve verificar:
- Integridade.
- Origem.
- Versão.
- Assinatura quando aplicável.
- Permissões.
- Compatibilidade.

Não execute automaticamente código desconhecido.

---

# PARTE 17 — CHAMADAS ADAPTATIVAS

Melhore o sistema de chamadas existente.

Não reescreva o mecanismo atual sem necessidade.

## 17.1. Adaptive Calls

Selecione a arquitetura de comunicação de acordo com o tamanho da chamada e a capacidade dos dispositivos.

Possibilidades:
- P2P direto.
- Mesh para grupos pequenos.
- SFU comunitário ou voluntário para grupos maiores.
- Relay como alternativa.

Considere:
- Latência.
- Largura de banda.
- Quantidade de participantes.
- Capacidade de CPU.
- Estabilidade.
- Privacidade.

Não prometa qualidade perfeita.

Não dependa obrigatoriamente de um servidor centralizado.

## 17.2. Live Collaborative Objects

Disponibilize objetos colaborativos exclusivamente dentro das chamadas.

Exemplos:
- Quadro branco.
- Anotações.
- Desenhos.
- Diagramas.
- Pequenos painéis.
- Conteúdo visual compartilhado.

Sincronize os objetos entre participantes.

Implemente:
- Controle de alterações.
- Sincronização.
- Resolução de conflitos.
- Recuperação após desconexão.
- Permissões.
- Limites de recursos.

Não crie objetos automaticamente a partir das mensagens.

---

# PARTE 18 — ATUALIZAÇÕES DISTRIBUÍDAS

O sistema de atualizações já funciona no Windows, conforme informado pelo desenvolvedor.

Primeiro, verifique como ele funciona atualmente.

Preserve a implementação existente quando estiver correta.

Amplie para Linux e Android.

## Linux

Investigue:
- Compatibilidade com distribuições.
- Formatos de pacotes.
- Permissões.
- Atualização incremental.
- Verificação de integridade.
- Rollback.
- Compatibilidade de versões.

## Android

Investigue:
- Mecanismos oficiais de instalação.
- Permissões do sistema.
- Atualizações assinadas.
- Verificação de pacotes.
- Compatibilidade.
- Recuperação após falhas.

Não contorne as proteções do sistema operacional.

## Segurança das atualizações

Toda atualização deve:
1. Ser identificada.
2. Ter sua integridade verificada.
3. Ter sua autenticidade verificada.
4. Ser compatível com a instalação atual.
5. Ser instalada com segurança.
6. Ter recuperação em caso de falha.

Não apresente uma atualização como concluída antes da confirmação real.

---

# PARTE 19 — SEGURANÇA CONTRA ABUSOS

Crie proteções contra:

- Peer malicioso.
- Dados corrompidos.
- Arquivos inválidos.
- Tentativas de falsificação.
- Abuso de armazenamento.
- Abuso de largura de banda.
- Aplicativos maliciosos.
- Requisições excessivas.
- Repetição de eventos.
- Sincronização inconsistente.
- Uso indevido de permissões.

Implemente limites e validações em todos os pontos de entrada.

Não confie em dados recebidos apenas porque vieram de outro membro do servidor.

A rede deve validar mensagens, eventos, blocos, assinaturas e permissões.

---

# PARTE 20 — INTERFACE E EXPERIÊNCIA

A interface deve ser moderna, clara e familiar.

Idioma principal: português brasileiro.

Código, nomes de funções, variáveis, documentação técnica e mensagens internas de desenvolvimento: inglês.

Não faça alterações visuais desnecessárias.

Preserve a identidade visual existente.

Melhore:
- Indicadores de conexão.
- Estado de sincronização.
- Armazenamento utilizado.
- Configurações de contribuição.
- Controle de privacidade.
- Estado das réplicas.
- Histórico.
- Chamadas.
- Aplicativos.
- Recuperação de dados.

Não mostre dados falsos.

Se uma informação não estiver disponível, apresente um estado de indisponibilidade em vez de inventar valores.

---

# PARTE 21 — TESTES E VALIDAÇÃO

Toda implementação deve ser testada.

## 21.1. Testes de código

- Testes unitários.
- Testes de integração.
- Testes de regressão.
- Verificação de tipos.
- Lint.
- Build.

## 21.2. Testes de rede

- Peer disponível.
- Peer indisponível.
- Desconexão durante transferência.
- Recuperação.
- Múltiplas rotas.
- Conexão LAN.
- Sincronização posterior.
- Ausência de bootstrap.
- Falha de relay.

## 21.3. Testes de armazenamento

- Quota mínima.
- Quota máxima.
- Armazenamento cheio.
- Evicção.
- Proteção da última cópia.
- Recuperação de mensagens.
- Transferência interrompida.
- Blocos corrompidos.
- Hash incorreto.
- Arquivo original restaurado.

## 21.4. Testes de segurança

- Peer não autorizado.
- Evento inválido.
- Assinatura inválida.
- Aplicativo sem permissão.
- Tentativa de ultrapassar quotas.
- Atualização inválida.
- Revogação de dispositivo.

## 21.5. Testes multiplataforma

Verifique Windows, Linux e Android conforme os ambientes disponíveis.

Não afirme que um sistema foi testado se o ambiente necessário não estava disponível.

---

# PARTE 22 — IMPLANTAÇÃO E DISTRIBUIÇÃO

A implantação deve ser prática e segura.

Verifique:
- Builds.
- Instaladores.
- Scripts.
- Dependências.
- Variáveis de ambiente.
- Configurações.
- Compatibilidade.
- Atualizações.
- Migrações.
- Recuperação.

Automatize processos repetitivos quando isso trouxer benefícios reais.

Crie ou melhore pipelines de CI/CD.

Não publique releases sem autorização explícita.

Não altere ambientes de produção sem autorização.

Não apague dados reais.

Não execute migrações destrutivas sem aprovação.

---

# PARTE 23 — PLANO DE EXECUÇÃO

Divida a evolução em etapas.

## ETAPA 0 — Auditoria

- Inspecionar o projeto.
- Identificar funcionalidades.
- Identificar riscos.
- Verificar agentes e modelos.
- Executar build e testes iniciais.

## ETAPA 1 — Fundação

- Corrigir problemas críticos.
- Melhorar integridade.
- Melhorar segurança.
- Melhorar controle de recursos.
- Melhorar sincronização.

## ETAPA 2 — Rede

- Melhorar descoberta.
- Melhorar P2P.
- Melhorar recuperação.
- Melhorar rotas alternativas.
- Implementar melhorias de descentralização.

## ETAPA 3 — Armazenamento

- Storage Guard.
- Replicação.
- Replica Intelligence.
- IMR.
- Recuperação.
- StormVault.

## ETAPA 4 — Identidade e propriedade

- Migração entre dispositivos.
- Pareamento.
- Revogação.
- Transferência de servidores.
- Consistência distribuída.

## ETAPA 5 — Experiência

- Network Map.
- Activity Stream.
- Community Memory.
- Presence Engine.
- Melhorias de interface.

## ETAPA 6 — Aplicativos e chamadas

- Sandbox.
- APIs.
- Ecossistema P2P.
- Adaptive Calls.
- Live Collaborative Objects.

## ETAPA 7 — Multiplataforma

- Atualizações Linux.
- Atualizações Android.
- Builds.
- Instaladores.
- Rollback.
- CI/CD.

A ordem pode ser ajustada quando houver dependências técnicas justificadas.

Não implemente tudo de uma vez sem testes intermediários.

---

# PARTE 24 — GESTÃO DO TRABALHO E CONTEXTO

Mantenha um arquivo de acompanhamento no repositório, por exemplo:

`DEVELOPMENT_STATUS.md`

Ele deve registrar:

- Versão analisada.
- Arquitetura identificada.
- Funcionalidades existentes.
- Funcionalidades pendentes.
- Agentes utilizados.
- Tarefas delegadas.
- Arquivos alterados.
- Decisões arquiteturais.
- Problemas encontrados.
- Testes executados.
- Resultados.
- Próximas tarefas.

Mantenha as informações atualizadas após cada etapa importante.

Não crie documentação duplicada sem necessidade.

Evite perder decisões anteriores durante a execução.

Se o contexto do agente ficar grande, utilize o arquivo de acompanhamento para continuar de forma consistente.

---

# PARTE 25 — REGRAS ABSOLUTAS

1. Não reescrever o projeto inteiro sem justificativa.
2. Não remover funcionalidades existentes sem autorização.
3. Não criar funcionalidades fictícias.
4. Não usar dados simulados como se fossem reais.
5. Não baixar automaticamente mídias e arquivos.
6. Não obrigar usuários a compartilhar arquivos.
7. Não reduzir a qualidade original dos arquivos.
8. Não eliminar automaticamente a última cópia conhecida.
9. Não expor IPs ou fingerprints de identidade no Network Map.
10. Não permitir aplicativos sem isolamento e permissões.
11. Não depender obrigatoriamente de serviços pagos.
12. Não criar dependências centralizadas desnecessárias.
13. Não publicar versões sem autorização.
14. Não alterar produção sem autorização.
15. Não declarar testes concluídos sem executá-los.
16. Não declarar implantação concluída sem verificar o resultado.
17. Não inventar execução de subagentes.
18. Não modificar arquivos sem compreender sua função.
19. Não duplicar sistemas existentes.
20. Não sacrificar a segurança para ganhar velocidade.

---

# PARTE 26 — PRIMEIRA EXECUÇÃO

Ao receber este prompt, não comece imediatamente a modificar arquivos aleatórios.

Execute esta sequência:

**Fase A — Preparação**
- Verifique o modelo principal.
- Verifique os modelos DeepSeek.
- Verifique os agentes disponíveis.
- Identifique como o OpenCode executa subagentes.
- Verifique o estado do repositório.

**Fase B — Auditoria**
- Faça a análise completa.
- Execute os testes existentes.
- Identifique problemas.
- Crie a matriz de funcionalidades.

**Fase C — Planejamento**
- Organize tarefas por dependência.
- Identifique tarefas paralelizáveis.
- Distribua tarefas aos subagentes.
- Defina critérios de aceitação.

**Fase D — Implementação**
- Comece pelos problemas de maior impacto.
- Delegue tarefas práticas.
- Integre resultados.
- Execute testes continuamente.

**Fase E — Validação**
- Revise o código.
- Teste as integrações.
- Corrija regressões.
- Atualize a documentação.
- Registre o estado real.

**Fase F — Continuidade**
- Não pare depois de apresentar o relatório.
- Continue implementando melhorias seguras.
- Trabalhe em etapas pequenas e verificáveis.
- Mantenha o projeto funcional.

---

# RESULTADO ESPERADO

O DisTorrent deve evoluir para uma plataforma de comunicação com:

- Servidores e grupos tradicionais.
- Mensagens distribuídas.
- Armazenamento P2P controlado.
- Recuperação inteligente de dados.
- Criptografia.
- Integridade verificável.
- Rede resiliente.
- Descoberta descentralizada.
- Mapa da rede.
- Migração entre dispositivos.
- Transferência de propriedade.
- Backup StormVault.
- Community Memory.
- Histórico de atividades.
- Presença distribuída.
- Aplicativos P2P.
- Chamadas adaptativas.
- Objetos colaborativos em chamadas.
- Atualizações multiplataforma.
- Controle de recursos.
- Segurança contra peers maliciosos.

**A meta não é apenas adicionar funcionalidades. É construir uma infraestrutura de comunicação descentralizada que seja realmente utilizável, confiável, sustentável e independente de serviços centralizados obrigatórios.**

Comece pela auditoria real da versão existente e avance para implementações verificáveis, utilizando Kimi como coordenador e DeepSeek como equipe de execução sempre que disponíveis.

---

> **Nota de encerramento:** este arquivo deve ser apagado somente quando todo o
> programa DI estiver concluído e o dono confirmar a remoção. Até lá, é a fonte
> oficial do objetivo e deve ser lido antes de cada bloco.
